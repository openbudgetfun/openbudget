//! Reads a receipt's printed fields for a person to review.
//!
//! Everything here runs on this server: nothing read from a receipt is sent
//! to an outside service. A PDF's text layer is read in process with the
//! reader's bounded PDF parser. Photos and scanned pages are read with
//! local optical character recognition when the server has the tools, and
//! otherwise fail closed so the person enters the details themselves.
//!
//! The field rules are the earlier server's: a field is filled only from
//! explicit printed evidence, amounts are exact minor units of one explicit
//! currency, and anything ambiguous or conflicting is left empty rather than
//! guessed.

use std::collections::BTreeSet;
use std::collections::HashSet;
use std::sync::LazyLock;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use chrono::NaiveDate;
use num_bigint::BigInt;
use openbudget_reader_types::ProblemCode;
use regex::Regex;

use super::media;
use super::ocr::OUTPUT_LIMIT;
use super::ocr::TIME_LIMIT;
use super::ocr::TIMED_OUT;

/// Fields read from a receipt. `None` is missing or ambiguous evidence.
/// Amounts are minor units of `currency_code`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Extraction {
	pub supplier: Option<String>,
	/// The purchase date as an ISO calendar date (YYYY-MM-DD).
	pub date: Option<String>,
	pub currency_code: Option<String>,
	pub net_minor: Option<i64>,
	pub tax_minor: Option<i64>,
	pub total_minor: Option<i64>,
	/// Nonblank text lines in reading order, including headings and totals.
	pub lines: Vec<String>,
	/// The text as read, with form feeds between PDF pages.
	pub raw_text: String,
}

/// A receipt could not be read. The message names no path and repeats no
/// text from the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExtractionError(pub String);

impl ExtractionError {
	pub(super) fn new(message: &str) -> Self {
		Self(message.to_owned())
	}
}

const MAX_PDF_PAGES: usize = 5;
const MAX_TEXT_BYTES: usize = 256 * 1024;
/// A photo is shrunk to this side before reading; Tesseract needs no more.
const READING_SIDE: u32 = 2600;
const READING_QUALITY: u8 = 90;

const UNREADABLE_PDF: &str = "Could not read the receipt PDF. Try a valid, clearer copy.";
const NO_TEXT: &str = "No readable receipt text was found. Try a clearer image or PDF.";

/// Reads one receipt: the earlier server's `extractReceipt`.
///
/// A PDF page with a text layer is read in process. A photo, and a PDF page
/// without text, are read with local OCR when the server has it (see
/// [`super::ocr`]); without it they fail closed. Every step shares one
/// deadline.
pub(crate) async fn extract_receipt(
	bytes: Vec<u8>,
	mime: &str,
	base_currency_code: &str,
) -> Result<Extraction, ExtractionError> {
	#[cfg(test)]
	if let Some(reader) = tests_hook::reader() {
		return reader(&bytes, mime, base_currency_code);
	}
	if bytes.is_empty() || bytes.len() > media::MAX_RECEIPT_BYTES {
		return Err(ExtractionError::new(
			"Receipt must be nonempty and no larger than 12 MiB.",
		));
	}
	let mime = mime.trim().to_ascii_lowercase();
	if !matches!(
		mime.as_str(),
		"image/png" | "image/jpeg" | "image/webp" | "application/pdf"
	) {
		return Err(ExtractionError::new("Upload a PNG, JPEG or PDF receipt."));
	}
	validate_file(&bytes, &mime)?;
	let deadline = std::time::Instant::now() + TIME_LIMIT;
	let raw = if mime == "application/pdf" {
		read_pdf(bytes, deadline).await?
	} else {
		read_photo(bytes, mime, deadline).await?
	};
	if !READABLE.is_match(&raw) {
		return Err(ExtractionError::new(NO_TEXT));
	}
	let base = base_currency_code.to_owned();
	blocking(deadline, move || Ok(read_fields(&raw, &base))).await
}

/// Runs bounded CPU work off the async threads, within the deadline.
async fn blocking<T: Send + 'static>(
	deadline: std::time::Instant,
	work: impl FnOnce() -> Result<T, ExtractionError> + Send + 'static,
) -> Result<T, ExtractionError> {
	let left = deadline.saturating_duration_since(std::time::Instant::now());
	match tokio::time::timeout(left, tokio::task::spawn_blocking(work)).await {
		Ok(Ok(result)) => result,
		Ok(Err(_)) => Err(ExtractionError::new(UNREADABLE_PDF)),
		Err(_) => Err(ExtractionError::new(TIMED_OUT)),
	}
}

/// Checks the signature and bounds raster dimensions before any decoding.
fn validate_file(bytes: &[u8], mime: &str) -> Result<(), ExtractionError> {
	if mime == "application/pdf" && bytes.starts_with(b"%PDF-") {
		return Ok(());
	}
	media::bounded_size(bytes, mime)
		.map(|_| ())
		.map_err(|problem| {
			ExtractionError::new(
				if problem.0.starts_with("Receipt image exceeds") {
					"Receipt image exceeds 50 megapixels or 12,000 pixels on one side. Resize it and try again."
				} else {
					problem.0
				},
			)
		})
}

/// A photo, shrunk for reading as the earlier server did: a bounded JPEG
/// rather than a full camera frame, and a WebP as a transient PNG.
async fn read_photo(bytes: Vec<u8>, mime: String, deadline: std::time::Instant) -> Result<String, ExtractionError> {
	if super::ocr::tools().is_none() {
		return Err(ExtractionError::new(super::ocr::UNAVAILABLE));
	}
	let (prepared, extension) = blocking(deadline, move || {
		let problem = |p: media::ImageProblem| ExtractionError::new(p.0);
		if mime == "image/webp" {
			return Ok((media::image_for_reader(&bytes, &mime).map_err(problem)?, "png"));
		}
		let extension = if mime == "image/png" { "png" } else { "jpg" };
		Ok(match media::optimize_with(&bytes, &mime, READING_SIDE, READING_QUALITY) {
			Ok(Some(smaller)) => (smaller.bytes, "jpg"),
			Ok(None) => (bytes, extension),
			Err(_) => {
				return Err(ExtractionError::new(
					"Could not prepare this receipt photo. Try a different JPEG or PNG.",
				));
			}
		})
	})
	.await?;
	super::ocr::read_image(&prepared, extension, deadline).await
}

/// Each page's text joined by form feeds. A page whose text layer holds no
/// letter or digit is rendered and read with OCR.
async fn read_pdf(bytes: Vec<u8>, deadline: std::time::Instant) -> Result<String, ExtractionError> {
	let bytes = std::sync::Arc::new(bytes);
	let source = bytes.clone();
	let mut pages = blocking(deadline, move || {
		crate::reader::receipt_pdf_pages(&source, MAX_PDF_PAGES).map_err(|code| {
			ExtractionError::new(match code {
				ProblemCode::TooManyPages => "Receipt PDF must contain at most 5 pages.",
				ProblemCode::InputTooLarge => OUTPUT_LIMIT,
				_ => UNREADABLE_PDF,
			})
		})
	})
	.await?;
	let mut text_bytes = 0;
	for (index, page) in pages.iter_mut().enumerate() {
		if !READABLE.is_match(page) {
			*page = super::ocr::read_pdf_page(&bytes, index + 1, deadline).await?;
		}
		text_bytes += page.len() + 1;
		if text_bytes > MAX_TEXT_BYTES {
			return Err(ExtractionError::new(OUTPUT_LIMIT));
		}
	}
	Ok(pages.join("\u{c}"))
}

/// At most two readings at a time across the server, as before; a third
/// caller is told it is busy rather than queued.
pub(crate) struct Slot(&'static AtomicUsize);

impl Slot {
	pub(crate) fn take(counter: &'static AtomicUsize) -> Option<Self> {
		counter
			.fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| (n < 2).then_some(n + 1))
			.ok()
			.map(|_| Self(counter))
	}
}

impl Drop for Slot {
	fn drop(&mut self) {
		self.0.fetch_sub(1, Ordering::AcqRel);
	}
}

pub(crate) static ACTIVE_EXTRACTIONS: AtomicUsize = AtomicUsize::new(0);
pub(crate) static ACTIVE_READS: AtomicUsize = AtomicUsize::new(0);

static READABLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}]").unwrap());

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Field {
	Net,
	Tax,
	Total,
}

/// A printed amount and the currency marks printed beside it.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Printed {
	value: String,
	marks: Vec<String>,
}

/// A complete label at the start of a line. The label's words match ASCII
/// case-insensitively only, as they did before.
fn label(pattern: &str) -> Regex {
	Regex::new(&format!(r"^(?i-u:{pattern})(?:\s*[:=]\s*|\s+|$)")).unwrap()
}

static FIELD_LABELS: LazyLock<[(Field, Regex); 3]> = LazyLock::new(|| {
	[
		(
			Field::Net,
			label(r"net(?: amount| total)?|sub[ -]?total|total excl\.? (?:vat|tax)"),
		),
		(
			Field::Tax,
			label(r"(?:total )?(?:sales tax|vat|gst|tax)(?: amount| total)?"),
		),
		(
			Field::Total,
			label(r"total[ \t]+paid|(?:grand |receipt )?total(?: incl\.? (?:vat|tax))?|amount due|total due"),
		),
	]
});
static SUPPLIER_LABEL: LazyLock<Regex> = LazyLock::new(|| label("merchant|supplier|sold by"));
static DATE_LABEL: LazyLock<Regex> =
	LazyLock::new(|| label("(?:purchase |transaction |receipt |invoice )?date"));
static CURRENCY_LABEL: LazyLock<Regex> = LazyLock::new(|| label("currency"));
static RECEIPT_TITLE: LazyLock<Regex> = LazyLock::new(|| {
	Regex::new(
		r"^(?i-u:(?:(?:tax |sales |payment |customer |card )?(?:receipt|invoice)|customer copy))$",
	)
	.unwrap()
});
static RECEIPT_METADATA: LazyLock<Regex> = LazyLock::new(|| {
	label(r"(?:invoice|receipt|order|registration|vat|tax) (?:no\.?|number|id)|cashier|terminal|telephone|phone")
});
static SUPPLIER_NAME: LazyLock<Regex> =
	LazyLock::new(|| Regex::new(r"^\p{L}[\p{L}\p{N} &.+,()’'/-]{1,119}$").unwrap());
static TAX_RATE: LazyLock<Regex> = LazyLock::new(|| {
	Regex::new(r"^@?\s*\(?[0-9]+(?:[.,][0-9]+)?\s*%\)?(?:\s*[:=]\s*|\s+)").unwrap()
});
const CURRENCY_MARK: &str =
	r"(?:[A-Z]{3}|(?:CA|AU|NZ|US|HK|SG|MX|EC|NT|A|S)\$|CN[¥￥]|[€£$¥￥₦₹₩₽₺₱₫₴₪฿₿])";
static MONEY: LazyLock<Regex> = LazyLock::new(|| {
	Regex::new(&format!(
		r"^(-\s*)?({CURRENCY_MARK})?\s*(\(\s*)?(-?(?:[0-9](?:[0-9., \xA0\u202F]*[0-9])?|[.,][0-9]+))\s*(\))?\s*({CURRENCY_MARK})?$"
	))
	.unwrap()
});
static STANDALONE_CURRENCY: LazyLock<Regex> =
	LazyLock::new(|| Regex::new(&format!("^{CURRENCY_MARK}$")).unwrap());
static LINE_BREAKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\r\n\u{c}]+").unwrap());

/// A string's length as the earlier server counted it (UTF-16 code units).
pub(crate) fn utf16_len(text: &str) -> usize {
	text.encode_utf16().count()
}

/// Extracts independent candidates without deriving amounts from each other.
pub(crate) fn read_fields(raw_text: &str, base_currency_code: &str) -> Extraction {
	let lines: Vec<String> = LINE_BREAKS
		.split(raw_text)
		.map(str::trim)
		.filter(|line| !line.is_empty())
		.map(str::to_owned)
		.collect();
	let mut amounts: Vec<(Field, Option<Printed>)> = Vec::new();
	let mut marks: BTreeSet<String> = BTreeSet::new();

	for line in lines.iter().filter(|line| utf16_len(line) <= 512) {
		if let Some(currency) = CURRENCY_LABEL.find(line) {
			let mark = line[currency.end()..].to_uppercase();
			if STANDALONE_CURRENCY.is_match(&mark) {
				marks.insert(mark);
			}
		}
		for (field, pattern) in FIELD_LABELS.iter() {
			let Some(found) = pattern.find(line) else {
				continue;
			};
			let mut value = line[found.end()..].to_owned();
			if *field == Field::Tax {
				value = TAX_RATE.replace(&value, "").into_owned();
			}
			let printed = read_printed_amount(&value);
			if let Some(printed) = &printed {
				marks.extend(printed.marks.iter().cloned());
			}
			// A bare label may introduce a wrapped figure. Its value is unknown.
			if value.is_empty() || printed.is_some() {
				amounts.push((*field, printed));
			}
			break;
		}
	}

	let currency = choose_currency(&marks, base_currency_code);
	let amount = |field: Field| {
		let printed: Vec<&Option<Printed>> = amounts
			.iter()
			.filter(|(f, _)| *f == field)
			.map(|(_, p)| p)
			.collect();
		amount_minor(&printed, currency)
	};
	Extraction {
		supplier: read_supplier(&lines),
		date: read_date(&lines),
		currency_code: currency.map(|c| c.code.to_owned()),
		net_minor: amount(Field::Net),
		tax_minor: amount(Field::Tax),
		total_minor: amount(Field::Total),
		lines: lines.clone(),
		raw_text: raw_text.to_owned(),
	}
}

/// Reads a whole amount, keeping its sign and any printed currency.
fn read_printed_amount(text: &str) -> Option<Printed> {
	let parenthesized = text.starts_with('(') && text.ends_with(')') && text.len() >= 2;
	let value = if parenthesized {
		text[1..text.len() - 1].trim()
	} else {
		text
	};
	let found = MONEY.captures(value)?;
	let amount_parenthesized = found.get(3).is_some();
	let signed = found.get(4)?.as_str();
	let leading_sign = found.get(1).is_some();
	let accounting = parenthesized || amount_parenthesized;
	if amount_parenthesized != found.get(5).is_some()
		|| (amount_parenthesized && parenthesized)
		|| (accounting && leading_sign)
		|| ((accounting || leading_sign) && signed.starts_with('-'))
	{
		return None;
	}
	Some(Printed {
		value: if accounting || leading_sign {
			format!("-{signed}")
		} else {
			signed.to_owned()
		},
		marks: [found.get(2), found.get(6)]
			.into_iter()
			.flatten()
			.map(|m| m.as_str().to_owned())
			.collect(),
	})
}

type Currency = &'static openbudget_money::Currency;

/// Intersects printed codes and symbols, using the budget's currency only to
/// settle a symbol that it matches.
fn choose_currency(marks: &BTreeSet<String>, base_currency_code: &str) -> Option<Currency> {
	let mut sets = marks.iter().map(|mark| currencies_for_mark(mark));
	let first = sets.next()?;
	let candidates = sets.fold(first, |a, b| a.intersection(&b).copied().collect());
	if candidates.len() == 1 {
		return candidates.into_iter().next().and_then(openbudget_money::currency_for_code);
	}
	let base = openbudget_money::currency_for_code(base_currency_code)?;
	candidates.contains(base.code).then_some(base)
}

/// The currencies an explicit code or a money-field symbol may stand for.
fn currencies_for_mark(mark: &str) -> HashSet<&'static str> {
	if mark.len() == 3
		&& let Some(currency) = openbudget_money::currency_for_code(mark)
		&& currency.code == mark
	{
		return HashSet::from([currency.code]);
	}
	let codes = match mark {
		"$" => Some(
			"USD CAD AUD NZD HKD SGD MXN ARS CLP COP UYU TWD JMD BBD BSD BMD BZD KYD FJD NAD SBD GYD LRD TTD XCD",
		),
		"£" => Some("GBP FKP GIP SHP"),
		"¥" | "￥" => Some("JPY CNY"),
		"CN¥" | "CN￥" => Some("CNY"),
		"US$" => Some("USD"),
		"AU$" | "A$" => Some("AUD"),
		"SG$" | "S$" => Some("SGD"),
		"MX$" => Some("MXN"),
		_ => None,
	};
	if let Some(codes) = codes {
		return codes
			.split(' ')
			.filter_map(openbudget_money::currency_for_code)
			.map(|c| c.code)
			.collect();
	}
	openbudget_money::CURRENCIES
		.iter()
		.filter(|c| c.symbol.trim() == mark)
		.map(|c| c.code)
		.collect()
}

/// A field only when its printed values resolve to one minor amount.
fn amount_minor(printed: &[&Option<Printed>], currency: Option<Currency>) -> Option<i64> {
	let currency = currency?;
	if printed.is_empty() {
		return None;
	}
	let values: HashSet<Option<i64>> = printed
		.iter()
		.map(|amount| {
			amount
				.as_ref()
				.and_then(|a| parse_minor(&a.value, currency.decimals))
		})
		.collect();
	if values.len() == 1 {
		values.into_iter().next().flatten()
	} else {
		None
	}
}

fn all_digits(text: &str) -> bool {
	!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// Validates every grouping and decimal reading, then converts exactly. More
/// than one reading, or a value outside 64 bits, gives nothing.
pub(crate) fn parse_minor(printed: &str, decimals: u8) -> Option<i64> {
	let signed = printed.starts_with('-');
	let number = if signed { &printed[1..] } else { printed }.replace(['\u{00A0}', '\u{202F}'], " ");
	let mut candidates: HashSet<BigInt> = HashSet::new();
	for separator in [None, Some('.'), Some(',')] {
		let position = separator.and_then(|s| number.rfind(s));
		if separator.is_some() && position.is_none() {
			continue;
		}
		let fraction = position.map_or("", |p| &number[p + 1..]);
		if position.is_some() && (fraction.len() > usize::from(decimals) || !all_digits(fraction)) {
			continue;
		}
		let whole = position.map_or(number.as_str(), |p| &number[..p]);
		let Some(digits) = whole_digits(whole, separator) else {
			continue;
		};
		let text = format!("{digits}{fraction:0<width$}", width = usize::from(decimals));
		let Ok(minor) = text.parse::<BigInt>() else {
			continue;
		};
		candidates.insert(if signed { -minor } else { minor });
	}
	if candidates.len() != 1 {
		return None;
	}
	i64::try_from(candidates.into_iter().next()?).ok()
}

/// Rejects mixed grouping separators and a grouping that is also the decimal.
fn whole_digits(text: &str, decimal: Option<char>) -> Option<String> {
	if text.is_empty() {
		return Some("0".into());
	}
	if all_digits(text) {
		return Some(text.into());
	}
	// ^[1-9]\d{0,2}([., ])\d{3}(?:\1\d{3})*$
	let bytes = text.as_bytes();
	let lead = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
	if !(1..=3).contains(&lead) || bytes[0] == b'0' {
		return None;
	}
	let grouping = *bytes.get(lead)?;
	if !matches!(grouping, b'.' | b',' | b' ') {
		return None;
	}
	let rest = &text[lead..];
	if rest.len() % 4 != 0 {
		return None;
	}
	for group in rest.as_bytes().chunks(4) {
		if group[0] != grouping || !group[1..].iter().all(u8::is_ascii_digit) {
			return None;
		}
	}
	if decimal == Some(grouping as char) {
		return None;
	}
	Some(text.replace(grouping as char, ""))
}

/// Prefers an explicitly labelled supplier to a plausible first heading.
fn read_supplier(lines: &[String]) -> Option<String> {
	let labels: BTreeSet<&str> = lines
		.iter()
		.filter_map(|line| SUPPLIER_LABEL.find(line).map(|m| &line[m.end()..]))
		.collect();
	if !labels.is_empty() {
		return (labels.len() == 1)
			.then(|| labels.into_iter().next())
			.flatten()
			.filter(|name| SUPPLIER_NAME.is_match(name))
			.map(str::to_owned);
	}
	let line = lines.iter().find(|line| !RECEIPT_TITLE.is_match(line))?;
	(SUPPLIER_NAME.is_match(line)
		&& !DATE_LABEL.is_match(line)
		&& date_candidates(line).is_empty()
		&& !RECEIPT_METADATA.is_match(line)
		&& !CURRENCY_LABEL.is_match(line)
		&& !FIELD_LABELS.iter().any(|(_, label)| label.is_match(line)))
	.then(|| line.clone())
}

static YEAR_FIRST: LazyLock<Regex> =
	LazyLock::new(|| Regex::new(r"^([0-9]{4})([-/])([0-9]{1,2})([-/])([0-9]{1,2})$").unwrap());
static YEAR_LAST: LazyLock<Regex> =
	LazyLock::new(|| Regex::new(r"^([0-9]{1,2})([-/.])([0-9]{1,2})([-/.])([0-9]{4})$").unwrap());
static DAY_FIRST: LazyLock<Regex> =
	LazyLock::new(|| Regex::new(r"^([0-9]{1,2})[ -]([a-zA-Z]+)[ -]([0-9]{4})$").unwrap());
static MONTH_FIRST: LazyLock<Regex> =
	LazyLock::new(|| Regex::new(r"^([a-zA-Z]+) ([0-9]{1,2}),? ([0-9]{4})$").unwrap());
static CLOCK_SUFFIX: LazyLock<Regex> = LazyLock::new(|| {
	Regex::new(r"[ Tt][0-9]{1,2}:[0-9]{2}(?::[0-9]{2})?(?:\s*[AaPp][Mm])?$").unwrap()
});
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

/// Prefers an explicit purchase date; a conflicting or ambiguous date gives
/// nothing.
fn read_date(lines: &[String]) -> Option<String> {
	let mut labeled: HashSet<Option<String>> = HashSet::new();
	let mut standalone: HashSet<Option<String>> = HashSet::new();
	for line in lines.iter().filter(|line| utf16_len(line) <= 128) {
		let label = DATE_LABEL.find(line);
		let rest = &line[label.map_or(0, |m| m.end())..];
		let printed = CLOCK_SUFFIX.replace(rest, "");
		let dates = date_candidates(&printed);
		if label.is_some() {
			if dates.is_empty() {
				labeled.insert(None);
			} else {
				labeled.extend(dates.into_iter().map(Some));
			}
		} else {
			standalone.extend(dates.into_iter().map(Some));
		}
	}
	let candidates = if labeled.is_empty() {
		standalone
	} else {
		labeled
	};
	if candidates.len() == 1 {
		candidates.into_iter().next().flatten()
	} else {
		None
	}
}

/// Every calendar-valid reading of an exact date string.
fn date_candidates(text: &str) -> BTreeSet<String> {
	let number = |s: &str| s.parse::<i64>().unwrap_or(0);
	if let Some(found) = YEAR_FIRST.captures(text)
		&& found[2] == found[4]
	{
		return civil_date(number(&found[1]), number(&found[3]), number(&found[5]))
			.into_iter()
			.collect();
	}
	if let Some(found) = YEAR_LAST.captures(text)
		&& found[2] == found[4]
	{
		let year = number(&found[5]);
		let first = number(&found[1]);
		let second = number(&found[3]);
		return [civil_date(year, first, second), civil_date(year, second, first)]
			.into_iter()
			.flatten()
			.collect();
	}
	let (name, day, year) = if let Some(found) = DAY_FIRST.captures(text) {
		(found[2].to_ascii_lowercase(), number(&found[1]), number(&found[3]))
	} else if let Some(found) = MONTH_FIRST.captures(text) {
		(found[1].to_ascii_lowercase(), number(&found[2]), number(&found[3]))
	} else {
		return BTreeSet::new();
	};
	let month = MONTHS
		.iter()
		.position(|month| *month == name || month[..3] == *name)
		.map_or(0, |index| index as i64 + 1);
	civil_date(year, month, day).into_iter().collect()
}

/// Refuses overflowed calendar dates such as 31 February.
fn civil_date(year: i64, month: i64, day: i64) -> Option<String> {
	if year < 1 || month < 1 || day < 1 {
		return None;
	}
	let date = NaiveDate::from_ymd_opt(
		i32::try_from(year).ok()?,
		u32::try_from(month).ok()?,
		u32::try_from(day).ok()?,
	)?;
	Some(date.format("%Y-%m-%d").to_string())
}

/// Clips to at most `limit` UTF-16 code units without splitting a character.
pub(crate) fn clip(text: &str, limit: usize) -> String {
	let mut units = 0;
	let mut end = 0;
	for (index, character) in text.char_indices() {
		units += character.len_utf16();
		if units > limit {
			break;
		}
		end = index + character.len_utf8();
	}
	text[..end].to_owned()
}

/// A test-only replacement for the reader, like the earlier server's
/// `debugReader`. It is per thread, so parallel tests never share one.
#[cfg(test)]
pub(crate) mod tests_hook {
	use std::cell::RefCell;
	use std::rc::Rc;

	use super::Extraction;
	use super::ExtractionError;

	pub(crate) type Reader = Rc<dyn Fn(&[u8], &str, &str) -> Result<Extraction, ExtractionError>>;

	thread_local! {
		static READER: RefCell<Option<Reader>> = const { RefCell::new(None) };
	}

	pub(crate) fn reader() -> Option<Reader> {
		READER.with_borrow(Clone::clone)
	}

	pub(crate) fn set(reader: Option<Reader>) {
		READER.with_borrow_mut(|slot| *slot = reader);
	}
}
