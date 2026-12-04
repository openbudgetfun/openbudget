//! What a speech engine heard, written the way [`crate::sentence::read`]
//! reads a typed note.
//!
//! Speech engines write most amounts as figures ("coffee £4.50"), but not
//! always: "four pounds fifty", "twelve dollars and thirty cents", "fifty
//! pence" or "two hundred and fifty" come back in words, and the sentence
//! reader, which never guesses at money, would find no amount in them.
//! [`written`] turns those words into figures and a currency symbol and
//! leaves every other word alone, so a spoken note goes through the same
//! reader, and the same checks, as a typed one. It never decides what the
//! note means.

/// A currency said in words: the symbol the sentence reader knows it by,
/// and the words for it and for its hundredth.
struct Spoken {
	symbol: &'static str,
	names: &'static [&'static str],
	hundredths: &'static [&'static str],
}

/// The currencies people name aloud. A bare "dollars" writes `$`, which
/// the reader takes as the budget's own dollar, or asks.
const SPOKEN: &[Spoken] = &[
	Spoken {
		symbol: "£",
		names: &["pound", "pounds", "quid"],
		hundredths: &["pence", "penny", "p"],
	},
	Spoken {
		symbol: "$",
		names: &["dollar", "dollars", "bucks"],
		hundredths: &["cent", "cents"],
	},
	Spoken {
		symbol: "€",
		names: &["euro", "euros"],
		hundredths: &["cent", "cents"],
	},
	Spoken {
		symbol: "₦",
		names: &["naira"],
		hundredths: &["kobo"],
	},
	Spoken {
		symbol: "₹",
		names: &["rupee", "rupees"],
		hundredths: &["paisa", "paise"],
	},
	Spoken {
		symbol: "¥",
		names: &["yen"],
		hundredths: &[],
	},
];

const UNITS: [&str; 20] = [
	"zero",
	"one",
	"two",
	"three",
	"four",
	"five",
	"six",
	"seven",
	"eight",
	"nine",
	"ten",
	"eleven",
	"twelve",
	"thirteen",
	"fourteen",
	"fifteen",
	"sixteen",
	"seventeen",
	"eighteen",
	"nineteen",
];

const TENS: [&str; 8] = [
	"twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

/// The longest number said in words that is written as a figure. Anything
/// bigger is left as it was said.
const LARGEST: u64 = 999_999_999;

/// `heard`, with amounts said in words written as figures. A speech
/// engine's closing full stop goes too, so "Coffee 4.50." reads as typed; a
/// question keeps its question mark.
pub fn written(heard: &str) -> String {
	let heard = heard.trim();
	let heard = heard.strip_suffix('.').unwrap_or(heard).trim_end();
	let words: Vec<&str> = heard
		.split_whitespace()
		.flat_map(|word| split_hyphen(word))
		.collect();
	let mut out: Vec<String> = Vec::with_capacity(words.len());
	let mut at = 0;
	while at < words.len() {
		if let Some((mut text, next)) = amount_at(&words, at) {
			// "three hundred pounds?" keeps its question mark.
			let last = words[next - 1];
			text.push_str(&last[last.trim_end_matches(PUNCTUATION).len()..]);
			out.push(text);
			at = next;
		} else {
			out.push(words[at].to_owned());
			at += 1;
		}
	}
	out.join(" ")
}

/// "twenty-five" said as one word is two number words; any other hyphened
/// word stays whole.
fn split_hyphen(word: &str) -> Vec<&str> {
	let parts: Vec<&str> = word.split('-').collect();
	if parts.len() == 2 && parts.iter().all(|part| number_word(&bare(part)).is_some()) {
		parts
	} else {
		vec![word]
	}
}

/// `word` lower-cased, without the comma or full stop a speech engine
/// leaves after it.
fn bare(word: &str) -> String {
	word.trim_end_matches(PUNCTUATION).to_lowercase()
}

/// What a speech engine writes after a word.
const PUNCTUATION: [char; 6] = [',', '.', '!', '?', ';', ':'];

/// What a number word is worth on its own.
fn number_word(word: &str) -> Option<u64> {
	if let Some(unit) = UNITS.iter().position(|unit| *unit == word) {
		return Some(unit as u64);
	}
	TENS.iter()
		.position(|ten| *ten == word)
		.map(|ten| (ten as u64 + 2) * 10)
}

fn scale_word(word: &str) -> Option<u64> {
	match word {
		"hundred" => Some(100),
		"thousand" => Some(1_000),
		"million" => Some(1_000_000),
		_ => None,
	}
}

fn spoken_currency(word: &str) -> Option<&'static Spoken> {
	SPOKEN.iter().find(|spoken| spoken.names.contains(&word))
}

fn hundredth_word(word: &str) -> Option<&'static Spoken> {
	SPOKEN
		.iter()
		.find(|spoken| spoken.hundredths.contains(&word))
}

/// The last part of a number said so far, which decides what may follow.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Last {
	/// Nothing yet, or a scale above a hundred: any number word may follow.
	Open,
	/// "twenty": a unit may follow, as in "twenty five".
	Tens,
	/// "five", "fifteen", or tens and a unit: only a scale may follow.
	Units,
	/// "hundred": tens or units may follow, with or without "and".
	Hundred,
}

/// A whole number said in words or written as a figure, from `at`: its
/// value, the index after it, and whether it held a number word.
fn whole_at(words: &[&str], at: usize) -> Option<(u64, usize, bool)> {
	let first = bare(words.get(at)?);
	if !first.is_empty() && first.bytes().all(|byte| byte.is_ascii_digit()) {
		// A figure, which a scale word may follow: "2 thousand".
		let value: u64 = first.parse().ok()?;
		return match words.get(at + 1).and_then(|word| scale_word(&bare(word))) {
			Some(scale) if value * scale <= LARGEST => Some((value * scale, at + 2, true)),
			_ => Some((value, at + 1, false)),
		};
	}
	let mut total: u64 = 0;
	let mut current: u64 = 0;
	let mut last = Last::Open;
	let mut next = at;
	let mut any = false;
	if first == "a"
		&& words
			.get(at + 1)
			.and_then(|word| scale_word(&bare(word)))
			.is_some()
	{
		// "a hundred", "a thousand".
		current = 1;
		last = Last::Units;
		next += 1;
	}
	while let Some(word) = words.get(next) {
		let word = bare(word);
		if let Some(value) = number_word(&word) {
			let follows = match last {
				Last::Open | Last::Hundred => true,
				Last::Tens => value < 10 && value > 0,
				Last::Units => false,
			};
			if !follows {
				break;
			}
			current += value;
			last = if value >= 20 && value % 10 == 0 {
				Last::Tens
			} else {
				Last::Units
			};
		} else if let Some(scale) = scale_word(&word) {
			if !any && current == 0 {
				break;
			}
			if scale == 100 {
				if current >= 100 || last == Last::Hundred {
					break;
				}
				current *= 100;
				last = Last::Hundred;
			} else {
				total += current * scale;
				current = 0;
				last = Last::Open;
			}
		} else if word == "and"
			&& any && (total + current) >= 100
			&& matches!(last, Last::Hundred | Last::Open)
			&& words
				.get(next + 1)
				.and_then(|word| number_word(&bare(word)))
				.is_some()
		{
			// "two hundred and fifty".
			next += 1;
			continue;
		} else {
			break;
		}
		any = true;
		next += 1;
		if total + current > LARGEST {
			return None;
		}
		if words[next - 1].ends_with([',', '.']) {
			break;
		}
	}
	any.then_some((total + current, next, true))
}

/// A figure with a decimal mark ("4.50"), as whole and hundredths.
fn decimal_figure(word: &str) -> Option<(u64, u64)> {
	let (whole, fraction) = word.split_once('.')?;
	if whole.is_empty()
		|| !(1..=2).contains(&fraction.len())
		|| !whole
			.bytes()
			.chain(fraction.bytes())
			.all(|byte| byte.is_ascii_digit())
	{
		return None;
	}
	let hundredths: u64 = fraction.parse().ok()?;
	Some((
		whole.parse().ok()?,
		if fraction.len() == 1 {
			hundredths * 10
		} else {
			hundredths
		},
	))
}

/// The hundredths said after "point": "point five" is 50, "point five
/// zero" and "point fifty" are 50, "point oh five" is 5.
fn point_at(words: &[&str], at: usize) -> Option<(u64, usize)> {
	let digit = |word: &str| match word {
		"oh" | "o" => Some(0),
		_ => number_word(word).filter(|value| *value < 10),
	};
	let first = bare(words.get(at)?);
	if let Some(tens) = digit(&first) {
		if let Some(ones) = words.get(at + 1).and_then(|word| digit(&bare(word))) {
			return Some((tens * 10 + ones, at + 2));
		}
		return Some((tens * 10, at + 1));
	}
	let value = number_word(&first).filter(|value| (10..100).contains(value))?;
	if value >= 20 && value % 10 == 0 {
		if let Some(ones) = words
			.get(at + 1)
			.and_then(|word| number_word(&bare(word)))
			.filter(|value| (1..10).contains(value))
		{
			return Some((value + ones, at + 2));
		}
	}
	Some((value, at + 1))
}

/// An amount said in words starting at `at`, written as the reader reads
/// it, and the index after it. A figure on its own is left to the reader,
/// and so is a lone "one" or "a", which is more often a word than money.
fn amount_at(words: &[&str], at: usize) -> Option<(String, usize)> {
	// "4.50 pounds".
	if let Some((whole, hundredths)) = decimal_figure(words[at])
		&& let Some(spoken) = words
			.get(at + 1)
			.and_then(|word| spoken_currency(&bare(word)))
	{
		return Some((
			format!("{}{}", spoken.symbol, figure(whole, Some(hundredths))),
			at + 2,
		));
	}
	// "fifty pence" on its own.
	let (whole, mut next, said) = whole_at(words, at)?;
	if let Some(spoken) = words.get(next).and_then(|word| hundredth_word(&bare(word))) {
		if (1..100).contains(&whole) {
			return Some((format!("{}0.{whole:02}", spoken.symbol), next + 1));
		}
		return None;
	}
	let mut hundredths = None;
	if words.get(next).map(|word| bare(word)).as_deref() == Some("point") {
		let (value, after) = point_at(words, next + 1)?;
		hundredths = Some(value);
		next = after;
	}
	let currency = words
		.get(next)
		.and_then(|word| spoken_currency(&bare(word)));
	let Some(spoken) = currency else {
		// No currency: write the number as a figure only when it was said
		// in words and is clearly a number, not "one" or "a".
		if !said || (whole <= 1 && hundredths.is_none()) {
			return None;
		}
		return Some((figure(whole, hundredths), next));
	};
	next += 1;
	// "four pounds fifty", "twelve dollars and thirty cents".
	if hundredths.is_none() && !spoken.hundredths.is_empty() {
		let mut after = next;
		if words.get(after).map(|word| bare(word)).as_deref() == Some("and") {
			after += 1;
		}
		if let Some((value, end, _)) = whole_at(words, after)
			&& value < 100
		{
			let unit = words
				.get(end)
				.and_then(|word| hundredth_word(&bare(word)))
				.filter(|unit| unit.symbol == spoken.symbol);
			// "and" needs the unit after it: "five pounds and two coffees"
			// is not £5.02.
			if unit.is_some() || after == next {
				hundredths = Some(value);
				next = if unit.is_some() { end + 1 } else { end };
			}
		}
	}
	Some((
		format!("{}{}", spoken.symbol, figure(whole, hundredths)),
		next,
	))
}

fn figure(whole: u64, hundredths: Option<u64>) -> String {
	match hundredths {
		Some(hundredths) => format!("{whole}.{hundredths:02}"),
		None => whole.to_string(),
	}
}

#[cfg(test)]
mod tests {
	use super::written;

	#[test]
	fn figures_and_other_words_stay_as_they_were_said() {
		assert_eq!(written("Coffee £4.50."), "Coffee £4.50");
		assert_eq!(written("go to March"), "go to March");
		assert_eq!(written("salary 2840 got"), "salary 2840 got");
		assert_eq!(written("  rent 900  "), "rent 900");
		assert_eq!(
			written("Can I afford a holiday for three hundred pounds?"),
			"Can I afford a holiday for £300?"
		);
		assert_eq!(
			written("taxi twelve pounds, bus two pounds"),
			"taxi £12, bus £2"
		);
	}

	#[test]
	fn amounts_said_with_a_currency_are_written_with_its_symbol() {
		assert_eq!(written("coffee four pounds fifty"), "coffee £4.50");
		assert_eq!(written("coffee four pounds fifty pence"), "coffee £4.50");
		assert_eq!(
			written("lunch twelve dollars and thirty cents"),
			"lunch $12.30"
		);
		assert_eq!(written("bus fare fifty pence"), "bus fare £0.50");
		assert_eq!(written("taxi five thousand naira"), "taxi ₦5000");
		assert_eq!(written("rent two hundred and fifty euros"), "rent €250");
		assert_eq!(written("snacks a hundred quid"), "snacks £100");
		assert_eq!(written("12 pounds for cinema"), "£12 for cinema");
		assert_eq!(written("books twenty-five dollars"), "books $25");
	}

	#[test]
	fn a_point_says_the_hundredths() {
		assert_eq!(written("coffee four point five"), "coffee 4.50");
		assert_eq!(
			written("coffee four point five zero pounds"),
			"coffee £4.50"
		);
		assert_eq!(written("tea three point oh five"), "tea 3.05");
		assert_eq!(written("tea three point twenty five"), "tea 3.25");
	}

	#[test]
	fn numbers_in_words_become_figures() {
		assert_eq!(
			written("salary two thousand eight hundred and forty got"),
			"salary 2840 got"
		);
		assert_eq!(
			written("move forty from fun to groceries"),
			"move 40 from fun to groceries"
		);
		assert_eq!(written("groceries sixty three"), "groceries 63");
	}

	#[test]
	fn words_that_only_look_like_numbers_stay_words() {
		assert_eq!(written("coffee for one 4.50"), "coffee for one 4.50");
		assert_eq!(written("a coffee 3"), "a coffee 3");
		assert_eq!(written("five pounds and two coffees"), "£5 and 2 coffees");
		assert_eq!(written("well-known shop 4"), "well-known shop 4");
	}

	#[test]
	fn two_numbers_said_in_a_row_stay_two_numbers() {
		// "four fifty" could be 4.50 or 450: the reader asks.
		assert_eq!(written("coffee four fifty"), "coffee 4 50");
	}
}
