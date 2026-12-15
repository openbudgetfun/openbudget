//! Reading a short typed sentence on the device, deterministically.
//!
//! [`read`] turns what someone typed ("coffee 4.50", "salary 2840 got",
//! "go to March", "cover my overspending from groceries") into exactly one
//! [`Reading`]. It runs on every keystroke, so it never waits, never calls a
//! model and never guesses a fact that changes money: when the amount, its
//! currency or the date could mean two things, it says so instead
//! ([`Unclear`], [`Unsure`]), and the caller asks one question or offers
//! the form.
//!
//! Names are matched against the budget's own: its categories, accounts and
//! payees, passed in [`Context`]. Nothing here knows about any particular
//! budget, screen or server.

use chrono::Datelike;
use chrono::Days;
use chrono::Months;
use chrono::NaiveDate;
use chrono::Weekday;
use openbudget_money::CURRENCIES;
use openbudget_money::Currency;
use openbudget_money::MAX_SAFE_MINOR;
use openbudget_money::currency_for_code;

/// The longest sentence read. Anything longer is not a quick note.
pub const MAX_CHARS: usize = 200;

/// Something in the budget with a name a sentence can mention.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name {
	pub id: String,
	pub name: String,
}

impl Name {
	pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
		Self {
			id: id.into(),
			name: name.into(),
		}
	}
}

/// An account money can be recorded in, with the currency it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountName {
	pub id: String,
	pub name: String,
	pub currency: String,
}

/// What the reader knows about the budget the sentence was typed in.
#[derive(Clone, Copy, Debug)]
pub struct Context<'a> {
	/// The budget's today, in its own time zone.
	pub today: NaiveDate,
	/// The budget's currency code.
	pub currency: &'a str,
	/// The budget's categories, the likeliest first.
	pub categories: &'a [Name],
	/// The accounts money can be recorded in.
	pub accounts: &'a [AccountName],
	/// The payees the budget already knows.
	pub payees: &'a [Name],
}

/// What a sentence was read as. There is always exactly one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reading {
	/// Nothing was typed.
	Empty,
	/// Money spent or received.
	Entry(Entry),
	/// A place to go: a screen, a month, a category or an account.
	Go(Go),
	/// Covering overspending from somewhere.
	Cover(Cover),
	/// Moving money between categories.
	Move(Move),
	/// The transaction form, by hand.
	ByHand,
	/// Something OpenBudget does not do.
	Cant(Cant),
	/// A question, which only the Money Guide can answer.
	Question,
	/// Money was mentioned, but how much, in what currency or when could
	/// not be told for certain.
	Unclear(Unclear),
	/// Nothing the reader knows.
	Unknown,
}

/// Which way money went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
	Out,
	In,
}

/// Who the money went to or came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Payee {
	/// A payee the budget knows.
	Known(Name),
	/// Words that were not a category, an account or a known payee, as
	/// typed.
	Text(String),
}

impl Payee {
	pub fn name(&self) -> &str {
		match self {
			Self::Known(name) => &name.name,
			Self::Text(text) => text,
		}
	}
}

/// Money spent or received, as far as the sentence said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
	/// The amount, in the minor units of `currency`. Always above zero.
	pub minor: i64,
	/// The currency code the amount is in.
	pub currency: String,
	pub flow: Flow,
	/// The category's id, when a word named one.
	pub category: Option<String>,
	pub payee: Option<Payee>,
	/// The account's id, when a word named one.
	pub account: Option<String>,
	pub date: NaiveDate,
	/// Whether the sentence said the date, rather than it being today.
	pub dated: bool,
	/// The one fact still to ask about, if any.
	pub unsure: Option<Unsure>,
}

/// The one question an entry still needs answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unsure {
	/// Spending with nothing to tell which category it belongs to.
	Purpose,
	/// A date like 03/04, which reads either way round. The day-first
	/// reading comes first.
	Date([NaiveDate; 2]),
}

/// Why the money in a sentence could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unclear {
	/// The amount, as typed, could be two amounts (`1,234`) or none.
	Amount(String),
	/// A currency symbol that could be more than one currency (`¥`), none
	/// of them held here.
	Currency(String),
	/// A currency no account here holds, by its code.
	Unheld(String),
	/// More than one amount.
	Several,
	/// A date after today.
	Future,
	/// Money coming back, which belongs in the category it left.
	Refund,
}

/// A place a sentence names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Go {
	Place(Place),
	/// A month, as the first day of it, and the other month it could mean
	/// when the year was not said.
	Month {
		month: NaiveDate,
		other: Option<NaiveDate>,
	},
	Category(Name),
	Account(Name),
}

/// A screen of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
	Plan,
	Accounts,
	Reflect,
	Recurring,
	Taxes,
	Books,
	Guide,
	Settings,
}

/// Where money for a cover or a move comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
	ReadyToAssign,
	Category(String),
}

/// "Cover my overspending from groceries".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cover {
	/// One category's id, or every overspent category when `None`.
	pub category: Option<String>,
	pub source: Option<Source>,
}

/// "Move 20 from clothes to eating out".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
	/// The amount in the budget's minor units, when it was said.
	pub minor: Option<i64>,
	pub from: Option<Source>,
	/// The destination category's id.
	pub to: Option<String>,
}

/// Something OpenBudget does not do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cant {
	/// Buying, selling, swapping or staking.
	Trade,
	/// Sending money to someone.
	Send,
	/// An Ethereum-style address, which no reader can watch yet.
	EvmAddress,
}

/// Reads `text` in `context`. See the module documentation.
pub fn read(text: &str, context: &Context<'_>) -> Reading {
	let text = text.trim();
	if text.is_empty() {
		return Reading::Empty;
	}
	if text.chars().count() > MAX_CHARS || text.contains(['\n', '\r']) {
		return Reading::Unknown;
	}
	let words = Words::new(text);
	if words.is_empty() {
		return Reading::Unknown;
	}
	if words.raw.iter().any(|word| is_evm_address(word)) {
		return Reading::Cant(Cant::EvmAddress);
	}
	if let Some(cant) = cant(&words) {
		return Reading::Cant(cant);
	}
	if by_hand(&words) {
		return Reading::ByHand;
	}
	match words.lower[0].as_str() {
		"cover" => return cover(&words, context),
		"move" | "shift" => return moving(&words, context),
		_ => {}
	}
	if let Some(go) = go(&words, context) {
		return Reading::Go(go);
	}
	if text.ends_with('?') || QUESTION_WORDS.contains(&words.lower[0].as_str()) {
		return Reading::Question;
	}
	entry(&words, context)
}

const QUESTION_WORDS: &[&str] = &[
	"how", "what", "why", "when", "where", "which", "who", "can", "could", "should", "do", "does",
	"did", "is", "are", "will", "am", "was", "were",
];

/// The sentence's words, as typed and in lower case, with the punctuation
/// that only ends a word taken off.
struct Words {
	raw: Vec<String>,
	lower: Vec<String>,
}

impl Words {
	fn new(text: &str) -> Self {
		let raw: Vec<String> = text
			.split_whitespace()
			.map(|word| {
				word.trim_matches(['"', '“', '”', '(', ')'])
					.trim_end_matches(['?', '!', ';', ':', '.', ','])
					.trim_matches(['"', '“', '”', '(', ')'])
					.to_owned()
			})
			.filter(|word| !word.is_empty())
			.collect();
		let lower = raw.iter().map(|word| word.to_lowercase()).collect();
		Self { raw, lower }
	}

	fn is_empty(&self) -> bool {
		self.raw.is_empty()
	}

	fn len(&self) -> usize {
		self.raw.len()
	}

	fn joined(&self, from: usize) -> String {
		self.lower[from..].join(" ")
	}
}

fn is_evm_address(word: &str) -> bool {
	word.len() == 42
		&& (word.starts_with("0x") || word.starts_with("0X"))
		&& word[2..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn cant(words: &Words) -> Option<Cant> {
	match words.lower[0].as_str() {
		"buy" | "sell" | "trade" | "swap" | "stake" | "unstake" | "short" | "invest" | "mint" => {
			Some(Cant::Trade)
		}
		"send" | "venmo" | "zelle" => Some(Cant::Send),
		_ => None,
	}
}

fn by_hand(words: &Words) -> bool {
	let text = words.joined(0);
	matches!(
		text.as_str(),
		"form"
			| "the form"
			| "open the form"
			| "by hand"
			| "add by hand"
			| "add it by hand"
			| "transaction"
			| "add transaction"
			| "add a transaction"
			| "new transaction"
			| "add a transaction by hand"
			| "add transaction by hand"
	)
}

// ---------------------------------------------------------------- names

/// A name's words, in lower case, with anything but letters and digits
/// taken off each.
fn name_words(name: &str) -> Vec<String> {
	name.split(|c: char| c.is_whitespace() || c == '-' || c == '/' || c == '&')
		.map(|word| {
			word.chars()
				.filter(|c| c.is_alphanumeric() || *c == '\'')
				.collect::<String>()
				.to_lowercase()
		})
		.filter(|word| !word.is_empty() && word != "and")
		.collect()
}

fn same_word(typed: &str, name: &str) -> bool {
	let typed: String = typed
		.chars()
		.filter(|c| c.is_alphanumeric() || *c == '\'')
		.collect();
	if typed == name {
		return true;
	}
	// Coffee and coffees, grocery and groceries.
	let stem = |word: &str| -> String {
		if let Some(base) = word.strip_suffix("ies") {
			format!("{base}y")
		} else if let Some(base) = word.strip_suffix('s') {
			base.to_owned()
		} else {
			word.to_owned()
		}
	};
	typed.len() > 2 && name.len() > 2 && stem(&typed) == stem(name)
}

/// Where a name was found among the words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Span {
	start: usize,
	end: usize,
}

/// The longest run of words, among those not yet `used`, that spells one
/// of `names`, and which name it is. Two names spelled by the same words
/// are not told apart, and neither is returned.
fn find_name<'a>(words: &Words, used: &[bool], names: &'a [Name]) -> Option<(&'a Name, Span)> {
	let mut best: Option<(&Name, Span)> = None;
	let mut tied = false;
	for name in names {
		let parts = name_words(&name.name);
		if parts.is_empty() || parts.len() > words.len() {
			continue;
		}
		for start in 0..=(words.len() - parts.len()) {
			let end = start + parts.len();
			if used[start..end].iter().any(|used| *used) {
				continue;
			}
			if !words.lower[start..end]
				.iter()
				.zip(&parts)
				.all(|(typed, part)| same_word(typed, part))
			{
				continue;
			}
			let span = Span { start, end };
			match &best {
				None => {
					best = Some((name, span));
					tied = false;
				}
				Some((current, found)) => {
					let current_len = found.end - found.start;
					if parts.len() > current_len {
						best = Some((name, span));
						tied = false;
					} else if parts.len() == current_len && current.id != name.id {
						tied = true;
					}
				}
			}
			break;
		}
	}
	if tied { None } else { best }
}

fn account_names(context: &Context<'_>) -> Vec<Name> {
	context
		.accounts
		.iter()
		.map(|account| Name::new(account.id.clone(), account.name.clone()))
		.collect()
}

fn mark(used: &mut [bool], span: Span) {
	for used in &mut used[span.start..span.end] {
		*used = true;
	}
}

// ---------------------------------------------------------------- money

/// What one word says about money.
#[derive(Clone, Debug, PartialEq, Eq)]
enum AmountWord {
	/// Not an amount.
	None,
	/// An amount, with the currency its symbol named.
	Amount {
		minor: i64,
		currency: &'static Currency,
	},
	/// It looks like an amount, but could be two, or is not exact.
	Unclear(String),
	/// A symbol no account here holds.
	Currency(String),
}

/// The currencies a sentence in `context` can be in: the budget's, then
/// its accounts', each once.
fn currencies(context: &Context<'_>) -> Vec<&'static Currency> {
	let mut found: Vec<&'static Currency> = Vec::new();
	for code in std::iter::once(context.currency).chain(
		context
			.accounts
			.iter()
			.map(|account| account.currency.as_str()),
	) {
		if let Some(currency) = currency_for_code(code)
			&& !found.iter().any(|known| known.code == currency.code)
		{
			found.push(currency);
		}
	}
	found
}

/// The currency `symbol` names among those the budget holds. A bare `$`
/// names any dollar, and the budget's own currency wins a tie.
fn currency_for_symbol(symbol: &str, held: &[&'static Currency]) -> Option<&'static Currency> {
	let matches: Vec<_> = held
		.iter()
		.copied()
		.filter(|currency| {
			let own = currency.symbol.trim();
			own == symbol || (symbol == "$" && own.ends_with('$'))
		})
		.collect();
	match matches.as_slice() {
		[only] => Some(only),
		[first, ..] if held.first().map(|budget| budget.code) == Some(first.code) => Some(first),
		_ => None,
	}
}

/// What a symbol no account here holds says: the currency, when only one
/// is written with it.
fn unheld(symbol: &str) -> Unclear {
	let mut named = CURRENCIES
		.iter()
		.filter(|currency| currency.symbol.trim() == symbol);
	match (named.next(), named.next()) {
		(Some(only), None) => Unclear::Unheld(only.code.to_owned()),
		_ => Unclear::Currency(symbol.to_owned()),
	}
}

/// Every symbol a currency is written with, longest first, so `CA$` is
/// tried before `$`.
fn symbols() -> Vec<&'static str> {
	let mut symbols: Vec<&'static str> = CURRENCIES
		.iter()
		.map(|currency| currency.symbol.trim())
		.filter(|symbol| !symbol.is_empty() && !symbol.chars().all(|c| c.is_ascii_alphabetic()))
		.collect();
	symbols.sort_by_key(|symbol| std::cmp::Reverse(symbol.len()));
	symbols.dedup();
	symbols
}

fn amount_word(word: &str, held: &[&'static Currency]) -> AmountWord {
	let budget = held[0];
	let mut digits = word;
	let mut currency = budget;
	let mut symbolled = false;
	for symbol in symbols() {
		if let Some(rest) = word
			.strip_prefix(symbol)
			.or_else(|| word.strip_suffix(symbol))
		{
			match currency_for_symbol(symbol, held) {
				Some(found) => currency = found,
				None if rest.chars().next().is_some_and(|c| c.is_ascii_digit()) => {
					return AmountWord::Currency(symbol.to_owned());
				}
				None => return AmountWord::None,
			}
			digits = rest;
			symbolled = true;
			break;
		}
	}
	if digits.starts_with('-') || digits.starts_with('+') {
		return if digits[1..]
			.chars()
			.next()
			.is_some_and(|c| c.is_ascii_digit())
		{
			AmountWord::Unclear(word.to_owned())
		} else {
			AmountWord::None
		};
	}
	if digits.is_empty() || !digits.chars().next().is_some_and(|c| c.is_ascii_digit()) {
		return AmountWord::None;
	}
	if !digits
		.bytes()
		.all(|byte| byte.is_ascii_digit() || byte == b'.' || byte == b',')
	{
		// "x12", "4pm", "2nd": a number that is not money.
		return if symbolled {
			AmountWord::Unclear(word.to_owned())
		} else {
			AmountWord::None
		};
	}
	match exact_minor(digits, currency.decimals) {
		Some(minor) if minor > 0 && minor <= MAX_SAFE_MINOR => {
			AmountWord::Amount { minor, currency }
		}
		_ => AmountWord::Unclear(word.to_owned()),
	}
}

/// The exact minor units `digits` spell, reading a comma or a dot as the
/// decimal mark when one or two digits follow it, and as a thousands mark
/// only when the other mark is also there. `1,234` and `1.234` could be
/// either, so they are not read.
fn exact_minor(digits: &str, decimals: u8) -> Option<i64> {
	let marks: Vec<(usize, char)> = digits
		.char_indices()
		.filter(|(_, c)| matches!(c, '.' | ','))
		.collect();
	let (whole, fraction): (String, &str) = match marks.as_slice() {
		[] => (digits.to_owned(), ""),
		[(at, _)] => {
			let (whole, fraction) = (&digits[..*at], &digits[at + 1..]);
			if whole.is_empty() || fraction.is_empty() || fraction.len() > 2 {
				return None;
			}
			(whole.to_owned(), fraction)
		}
		many => {
			let (decimal_at, decimal) = *many.last()?;
			let grouping = many[0].1;
			if many.iter().all(|(_, mark)| *mark == grouping) {
				// 1,234,567: every mark groups thousands.
				return grouped(digits, grouping).and_then(|whole| exact_minor(&whole, decimals));
			}
			// 1,234.56 or 1.234,56: the last mark is the decimal mark, and
			// every other mark groups thousands with the other character.
			if many[..many.len() - 1]
				.iter()
				.any(|(_, mark)| *mark != grouping || *mark == decimal)
			{
				return None;
			}
			let fraction = &digits[decimal_at + 1..];
			if fraction.is_empty() || fraction.len() > 2 {
				return None;
			}
			(grouped(&digits[..decimal_at], grouping)?, fraction)
		}
	};
	if fraction.len() > usize::from(decimals) {
		return None;
	}
	let mut minor: i64 = 0;
	for byte in whole.bytes().chain(fraction.bytes()) {
		minor = minor.checked_mul(10)?.checked_add(i64::from(byte - b'0'))?;
	}
	for _ in fraction.len()..usize::from(decimals) {
		minor = minor.checked_mul(10)?;
	}
	Some(minor)
}

/// The digits of `whole` when every `grouping` mark in it separates
/// groups of three.
fn grouped(whole: &str, grouping: char) -> Option<String> {
	let mut groups = whole.split(grouping);
	let first = groups.next()?;
	if first.is_empty() || first.len() > 3 {
		return None;
	}
	let mut joined = first.to_owned();
	for group in groups {
		if group.len() != 3 {
			return None;
		}
		joined.push_str(group);
	}
	Some(joined)
}

/// A currency code standing as its own word ("4.50 usd"), when an account
/// here holds it.
fn code_word(word: &str, held: &[&'static Currency]) -> Option<&'static Currency> {
	(word.len() == 3 && word.chars().all(|c| c.is_ascii_alphabetic()))
		.then(|| {
			held.iter()
				.copied()
				.find(|currency| currency.code.eq_ignore_ascii_case(word))
		})
		.flatten()
}

// ---------------------------------------------------------------- dates

const MONTHS: [&str; 12] = [
	"january",
	"february",
	"march",
	"april",
	"may",
	"june",
	"july",
	"august",
	"september",
	"october",
	"november",
	"december",
];

fn month_word(word: &str) -> Option<u32> {
	if word.len() < 3 {
		return None;
	}
	let word = if word == "sept" { "sep" } else { word };
	MONTHS
		.iter()
		.position(|month| *month == word || (word.len() == 3 && month.starts_with(word)))
		.map(|index| index as u32 + 1)
}

fn weekday_word(word: &str) -> Option<Weekday> {
	Some(match word {
		// "sat", "sun" and "wed" are words of their own.
		"monday" | "mon" => Weekday::Mon,
		"tuesday" | "tue" | "tues" => Weekday::Tue,
		"wednesday" => Weekday::Wed,
		"thursday" | "thu" | "thur" | "thurs" => Weekday::Thu,
		"friday" | "fri" => Weekday::Fri,
		"saturday" => Weekday::Sat,
		"sunday" => Weekday::Sun,
		_ => return None,
	})
}

/// The most recent `weekday` on or before `today`, or strictly before it
/// when `last` was said.
fn previous(today: NaiveDate, weekday: Weekday, last: bool) -> NaiveDate {
	let back = (7 + today.weekday().num_days_from_monday() - weekday.num_days_from_monday()) % 7;
	let back = if back == 0 && last { 7 } else { back };
	today - Days::new(u64::from(back))
}

/// What the words say about the date.
#[derive(Clone, Debug, PartialEq, Eq)]
enum DateRead {
	Said(NaiveDate),
	Either([NaiveDate; 2]),
	Future,
}

/// Finds the date in the words and marks the words it took.
fn date_in(words: &Words, used: &mut [bool], today: NaiveDate) -> Option<DateRead> {
	for index in 0..words.len() {
		if used[index] {
			continue;
		}
		let word = words.lower[index].as_str();
		let last = index > 0 && words.lower[index - 1] == "last" && !used[index - 1];
		let take = |used: &mut [bool]| {
			used[index] = true;
			if last {
				used[index - 1] = true;
			}
		};
		match word {
			"today" | "tonight" => {
				take(used);
				return Some(DateRead::Said(today));
			}
			"yesterday" => {
				take(used);
				return Some(DateRead::Said(today.pred_opt()?));
			}
			"tomorrow" => {
				take(used);
				return Some(DateRead::Future);
			}
			_ => {}
		}
		if let Some(weekday) = weekday_word(word) {
			take(used);
			return Some(DateRead::Said(previous(today, weekday, last)));
		}
		if let Some(read) = numeric_date(word, today) {
			used[index] = true;
			return Some(read);
		}
		// "3 dec", "3rd december", "dec 3".
		if let Some(month) = month_word(word) {
			let day_at = [index.checked_sub(1), Some(index + 1)]
				.into_iter()
				.flatten()
				.find(|at| {
					*at < words.len() && !used[*at] && day_word(&words.lower[*at]).is_some()
				});
			if let Some(at) = day_at {
				let day = day_word(&words.lower[at])?;
				used[index] = true;
				used[at] = true;
				return Some(match recent_date(today, month, day) {
					Some(date) => DateRead::Said(date),
					None => DateRead::Future,
				});
			}
		}
	}
	None
}

fn day_word(word: &str) -> Option<u32> {
	let digits = word
		.strip_suffix("st")
		.or_else(|| word.strip_suffix("nd"))
		.or_else(|| word.strip_suffix("rd"))
		.or_else(|| word.strip_suffix("th"))
		.unwrap_or(word);
	(!digits.is_empty() && digits.len() <= 2 && digits.bytes().all(|b| b.is_ascii_digit()))
		.then(|| digits.parse().ok())
		.flatten()
		.filter(|day| (1..=31).contains(day))
}

/// The most recent `day` of `month` that is not after today, this year or
/// last.
fn recent_date(today: NaiveDate, month: u32, day: u32) -> Option<NaiveDate> {
	let this_year = NaiveDate::from_ymd_opt(today.year(), month, day)?;
	if this_year <= today {
		Some(this_year)
	} else {
		NaiveDate::from_ymd_opt(today.year() - 1, month, day)
	}
}

/// `3/4`, `03/04/2026` or `3/4/26`: the day and the month either way round.
fn numeric_date(word: &str, today: NaiveDate) -> Option<DateRead> {
	let parts: Vec<&str> = word.split('/').collect();
	if !(2..=3).contains(&parts.len())
		|| parts
			.iter()
			.any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()))
	{
		return None;
	}
	let first: u32 = parts[0].parse().ok()?;
	let second: u32 = parts[1].parse().ok()?;
	let year = match parts.get(2) {
		Some(year) if year.len() == 4 => Some(year.parse::<i32>().ok()?),
		Some(year) if year.len() == 2 => Some(2000 + year.parse::<i32>().ok()?),
		Some(_) => return None,
		None => None,
	};
	let on = |day: u32, month: u32| {
		match year {
			Some(year) => NaiveDate::from_ymd_opt(year, month, day),
			None => recent_date(today, month, day),
		}
	};
	let day_first = on(first, second);
	let month_first = on(second, first);
	let read = match (day_first, month_first) {
		(Some(a), Some(b)) if a != b => DateRead::Either([a, b]),
		(Some(date), _) | (None, Some(date)) => DateRead::Said(date),
		(None, None) => return None,
	};
	Some(match read {
		DateRead::Said(date) if date > today => DateRead::Future,
		DateRead::Either(dates) if dates.iter().all(|date| *date > today) => DateRead::Future,
		DateRead::Either([a, b]) if a > today => DateRead::Said(b),
		DateRead::Either([a, b]) if b > today => DateRead::Said(a),
		other => other,
	})
}

// ---------------------------------------------------------------- entries

/// Words that say money came in, and are dropped from the payee.
const IN_VERBS: &[&str] = &["got", "received", "earned", "receive", "earn", "get"];
/// Words that say money came in, and name it well enough to be its payee.
const IN_NOUNS: &[&str] = &[
	"salary",
	"wages",
	"wage",
	"income",
	"paycheck",
	"paycheque",
	"payday",
];
/// Words that say money went out, and are dropped.
const OUT_VERBS: &[&str] = &["spent", "spend", "paid", "bought", "cost", "costs"];
/// Words with no meaning of their own here.
const FILLER: &[&str] = &[
	"on", "at", "for", "from", "to", "in", "into", "with", "using", "the", "a", "an", "my", "i",
	"some", "of", "and", "via", "by", "me", "it", "was", "just", "today's", "last",
];

fn entry(words: &Words, context: &Context<'_>) -> Reading {
	let held = currencies(context);
	if held.is_empty() {
		return Reading::Unknown;
	}
	let mut used = vec![false; words.len()];
	let date = date_in(words, &mut used, context.today);

	// The amount, and a currency code standing beside it.
	let mut amount = None;
	for (index, raw) in words.raw.iter().enumerate() {
		if used[index] {
			continue;
		}
		match amount_word(raw, &held) {
			AmountWord::None => {}
			AmountWord::Amount { minor, currency } => {
				if amount.is_some() {
					return Reading::Unclear(Unclear::Several);
				}
				used[index] = true;
				amount = Some((minor, currency, index));
			}
			AmountWord::Unclear(word) => return Reading::Unclear(Unclear::Amount(word)),
			AmountWord::Currency(symbol) => return Reading::Unclear(unheld(&symbol)),
		}
	}
	let Some((mut minor, mut currency, at)) = amount else {
		return Reading::Unknown;
	};
	for beside in [at.checked_sub(1), Some(at + 1)].into_iter().flatten() {
		if beside >= words.len() || used[beside] {
			continue;
		}
		let word = &words.lower[beside];
		// "£ 4.50": a symbol on its own beside the amount.
		if let Some(symbol) = symbols()
			.into_iter()
			.find(|symbol| *symbol == words.raw[beside])
		{
			match currency_for_symbol(symbol, &held) {
				Some(found) if found.code == currency.code => {}
				Some(found) => {
					match amount_word(&words.raw[at], &[found]) {
						AmountWord::Amount { minor: again, .. } => minor = again,
						_ => return Reading::Unclear(Unclear::Amount(words.raw[at].clone())),
					}
					currency = found;
				}
				None => return Reading::Unclear(unheld(symbol)),
			}
			used[beside] = true;
			continue;
		}
		if word.len() == 3 && word.chars().all(|c| c.is_ascii_alphabetic()) {
			if let Some(coded) = code_word(word, &held) {
				if coded.code != currency.code {
					// The digits were read in the budget's decimals; read
					// them again in the code's.
					match amount_word(&words.raw[at], &[coded]) {
						AmountWord::Amount { minor: again, .. } => minor = again,
						_ => return Reading::Unclear(Unclear::Amount(words.raw[at].clone())),
					}
					currency = coded;
				}
				used[beside] = true;
			} else if currency_for_code(word).is_some() && !is_word(word) {
				return Reading::Unclear(Unclear::Unheld(word.to_uppercase()));
			}
		}
	}

	let date = match date {
		Some(DateRead::Future) => return Reading::Unclear(Unclear::Future),
		Some(DateRead::Said(date)) => (date, true, None),
		Some(DateRead::Either(dates)) => (dates[0], true, Some(Unsure::Date(dates))),
		None => (context.today, false, None),
	};

	if words
		.lower
		.iter()
		.any(|word| matches!(word.as_str(), "refund" | "refunded" | "returned" | "return"))
	{
		return Reading::Unclear(Unclear::Refund);
	}

	// Which way: "paid me", "got", "salary" say money came in.
	let mut flow = Flow::Out;
	for index in 0..words.len() {
		if used[index] {
			continue;
		}
		let word = words.lower[index].as_str();
		let next = words.lower.get(index + 1).map(String::as_str);
		if matches!(word, "paid" | "sent" | "gave" | "owed") && next == Some("me") {
			flow = Flow::In;
			used[index] = true;
			used[index + 1] = true;
			if words.lower.get(index + 2).map(String::as_str) == Some("back") {
				used[index + 2] = true;
			}
		} else if IN_VERBS.contains(&word) {
			flow = Flow::In;
			used[index] = true;
		} else if IN_NOUNS.contains(&word) {
			flow = Flow::In;
		} else if OUT_VERBS.contains(&word) {
			used[index] = true;
		}
	}

	// An account named after from, into, with or on; or anywhere, by its
	// whole name.
	let accounts = account_names(context);
	let account = find_name(words, &used, &accounts).map(|(name, span)| {
		mark(&mut used, span);
		name.id.clone()
	});
	let category = if flow == Flow::Out {
		find_name(words, &used, context.categories).map(|(name, span)| {
			mark(&mut used, span);
			name.id.clone()
		})
	} else {
		None
	};
	let known = find_name(words, &used, context.payees).map(|(name, span)| {
		mark(&mut used, span);
		name.clone()
	});
	let rest: Vec<&str> = (0..words.len())
		.filter(|index| !used[*index])
		.filter(|index| !FILLER.contains(&words.lower[*index].as_str()))
		.map(|index| words.raw[index].as_str())
		.collect();
	let payee = match known {
		Some(name) => Some(Payee::Known(name)),
		None if rest.is_empty() => None,
		None => Some(Payee::Text(sentence_case(&rest.join(" ")))),
	};

	let unsure = date.2.or_else(|| {
		(flow == Flow::Out && category.is_none() && !context.categories.is_empty())
			.then_some(Unsure::Purpose)
	});
	Reading::Entry(Entry {
		minor,
		currency: currency.code.to_owned(),
		flow,
		category,
		payee,
		account,
		date: date.0,
		dated: date.1,
		unsure,
	})
}

/// Whether a three-letter word is an ordinary word rather than only a
/// currency code: "all" is Albania's lek, "top" is Tonga's paʻanga.
fn is_word(word: &str) -> bool {
	matches!(
		word,
		"all" | "top" | "try" | "bob" | "cup" | "mop" | "sos" | "gel" | "mad" | "cad" | "bam"
	) || FILLER.contains(&word)
}

fn sentence_case(text: &str) -> String {
	let mut chars = text.chars();
	match chars.next() {
		Some(first) => first.to_uppercase().chain(chars).collect(),
		None => String::new(),
	}
}

// ---------------------------------------------------------------- going

fn place_word(text: &str) -> Option<Place> {
	Some(match text {
		"plan" | "the plan" | "my plan" | "budget" | "my budget" | "the budget" => Place::Plan,
		"accounts" | "account" | "my accounts" | "register" => Place::Accounts,
		"reflect" | "reports" | "report" | "spending report" => Place::Reflect,
		"recurring" | "bills" | "subscriptions" | "schedules" => Place::Recurring,
		"taxes" | "tax" | "my taxes" | "tax return" => Place::Taxes,
		"books" | "journals" | "the books" | "receipts" => Place::Books,
		"money guide" | "guide" | "the guide" | "the money guide" | "assistant" => Place::Guide,
		"settings" | "more" | "preferences" => Place::Settings,
		_ => return None,
	})
}

fn go(words: &Words, context: &Context<'_>) -> Option<Go> {
	let from = match words.lower[0].as_str() {
		"go" | "open" | "show" | "view" | "see" | "jump" | "take" => {
			let skip = match words.lower.get(1).map(String::as_str) {
				Some("to" | "me") => 2,
				_ => 1,
			};
			match words.lower.get(skip).map(String::as_str) {
				Some("the" | "my") => skip + 1,
				_ => skip,
			}
		}
		_ => 0,
	};
	if from >= words.len() {
		return None;
	}
	let rest = words.joined(from);
	if let Some(place) = place_word(&rest) {
		return Some(Go::Place(place));
	}
	if let Some(month) = month_phrase(&words.lower[from..], context.today) {
		return Some(month);
	}
	let tail = Words {
		raw: words.raw[from..].to_vec(),
		lower: words.lower[from..].to_vec(),
	};
	let all = vec![false; tail.len()];
	let whole = |found: Option<(&Name, Span)>| {
		found
			.filter(|(_, span)| span.start == 0 && span.end == tail.len())
			.map(|(name, _)| name.clone())
	};
	if let Some(name) = whole(find_name(&tail, &all, context.categories)) {
		return Some(Go::Category(name));
	}
	if let Some(name) = whole(find_name(&tail, &all, &account_names(context))) {
		return Some(Go::Account(name));
	}
	None
}

fn month_phrase(words: &[String], today: NaiveDate) -> Option<Go> {
	let this = NaiveDate::from_ymd_opt(today.year(), today.month(), 1)?;
	let text = words.join(" ");
	let relative = match text.as_str() {
		"this month" | "now" => Some(this),
		"next month" => this.checked_add_months(Months::new(1)),
		"last month" | "previous month" => this.checked_sub_months(Months::new(1)),
		_ => None,
	};
	if let Some(month) = relative {
		return Some(Go::Month { month, other: None });
	}
	// 2027-03
	if let [word] = words
		&& let Some((year, month)) = word.split_once('-')
		&& year.len() == 4
		&& (1..=2).contains(&month.len())
	{
		let date = NaiveDate::from_ymd_opt(year.parse().ok()?, month.parse().ok()?, 1)?;
		return Some(Go::Month {
			month: date,
			other: None,
		});
	}
	let (month, year) = match words {
		[month] => (month_word(month)?, None),
		[month, year] if year.len() == 4 => (month_word(month)?, Some(year.parse::<i32>().ok()?)),
		_ => return None,
	};
	if let Some(year) = year {
		return Some(Go::Month {
			month: NaiveDate::from_ymd_opt(year, month, 1)?,
			other: None,
		});
	}
	// The most recent such month, this one included; the toast offers the
	// next one.
	let mut chosen = NaiveDate::from_ymd_opt(today.year(), month, 1)?;
	if chosen > this {
		chosen = NaiveDate::from_ymd_opt(today.year() - 1, month, 1)?;
	}
	let other = (chosen != this)
		.then(|| chosen.checked_add_months(Months::new(12)))
		.flatten();
	Some(Go::Month {
		month: chosen,
		other,
	})
}

// ---------------------------------------------------------------- moving

/// The words with "ready to assign" made one word, so its "to" is not
/// read as a move's destination.
fn with_ready_to_assign(words: &Words) -> Words {
	let mut raw = Vec::with_capacity(words.len());
	let mut lower = Vec::with_capacity(words.len());
	let mut index = 0;
	while index < words.len() {
		if words.lower[index..].starts_with(&["ready".into(), "to".into(), "assign".into()]) {
			raw.push(READY.to_owned());
			lower.push(READY.to_owned());
			index += 3;
		} else {
			raw.push(words.raw[index].clone());
			lower.push(words.lower[index].clone());
			index += 1;
		}
	}
	Words { raw, lower }
}

const READY: &str = "ready-to-assign";

fn source_name(words: &Words, used: &mut [bool], context: &Context<'_>) -> Option<Source> {
	if let Some(index) = words
		.lower
		.iter()
		.position(|word| word == READY || word == "unassigned")
	{
		used[index] = true;
		return Some(Source::ReadyToAssign);
	}
	find_name(words, used, context.categories).map(|(name, span)| {
		mark(used, span);
		Source::Category(name.id.clone())
	})
}

/// The words after `marker` up to the next of `stops`, as their own words.
fn after(words: &Words, marker: &str, stops: &[&str]) -> Option<Words> {
	let start = words.lower.iter().position(|word| word == marker)? + 1;
	let end = words.lower[start..]
		.iter()
		.position(|word| stops.contains(&word.as_str()))
		.map_or(words.len(), |end| start + end);
	(start < end).then(|| {
		Words {
			raw: words.raw[start..end].to_vec(),
			lower: words.lower[start..end].to_vec(),
		}
	})
}

fn cover(words: &Words, context: &Context<'_>) -> Reading {
	let words = &with_ready_to_assign(words);
	let source = after(words, "from", &["to", "for"]).map(|from| {
		let mut used = vec![false; from.len()];
		source_name(&from, &mut used, context)
	});
	// A source was named but is not a category here: don't guess.
	if let Some(None) = source {
		return Reading::Unknown;
	}
	let target = Words {
		raw: words.raw[1..].to_vec(),
		lower: words.lower[1..].to_vec(),
	};
	let end = target
		.lower
		.iter()
		.position(|word| word == "from")
		.unwrap_or(target.len());
	let target = Words {
		raw: target.raw[..end].to_vec(),
		lower: target.lower[..end].to_vec(),
	};
	let overspending = target.lower.iter().any(|word| {
		matches!(
			word.as_str(),
			"overspending" | "overspent" | "everything" | "all" | "it" | "them"
		)
	}) || target.is_empty();
	let category = if overspending {
		None
	} else {
		let used = vec![false; target.len()];
		match find_name(&target, &used, context.categories) {
			Some((name, _)) => Some(name.id.clone()),
			None => return Reading::Unknown,
		}
	};
	Reading::Cover(Cover {
		category,
		source: source.flatten(),
	})
}

fn moving(words: &Words, context: &Context<'_>) -> Reading {
	let words = &with_ready_to_assign(words);
	let held = currencies(context);
	let Some(budget) = held.first() else {
		return Reading::Unknown;
	};
	let mut minor = None;
	for word in &words.raw[1..] {
		match amount_word(word, &held) {
			AmountWord::Amount {
				minor: found,
				currency,
			} if currency.code == budget.code => {
				if minor.is_some() {
					return Reading::Unclear(Unclear::Several);
				}
				minor = Some(found);
			}
			AmountWord::Amount { .. } => {
				return Reading::Unclear(Unclear::Currency(word.clone()));
			}
			AmountWord::Unclear(word) => return Reading::Unclear(Unclear::Amount(word)),
			AmountWord::Currency(symbol) => return Reading::Unclear(Unclear::Currency(symbol)),
			AmountWord::None => {}
		}
	}
	let from = after(words, "from", &["to", "into"]).map(|from| {
		let mut used = vec![false; from.len()];
		source_name(&from, &mut used, context)
	});
	let to = after(words, "to", &["from"])
		.or_else(|| after(words, "into", &["from"]))
		.map(|to| {
			let used = vec![false; to.len()];
			find_name(&to, &used, context.categories).map(|(name, _)| name.id.clone())
		});
	// A place was named that is not a category here: don't guess.
	if matches!(from, Some(None)) || matches!(to, Some(None)) {
		return Reading::Unknown;
	}
	Reading::Move(Move {
		minor,
		from: from.flatten(),
		to: to.flatten(),
	})
}
