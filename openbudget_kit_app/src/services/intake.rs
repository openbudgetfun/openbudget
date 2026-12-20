//! Says what a dropped, pasted or picked file is, before anything is saved.
//!
//! Recognition is local and deterministic: it reads the file's type, name
//! and first bytes, and for text the CSV header and rows, or the shape and
//! checksum of a wallet address ([`wallet_address`]). Every source of
//! input (a drop, a paste, the picker, the camera) and, later, a reader
//! backed by a model, produces the same closed [`Recognition`], so the
//! confirmation that follows never needs to know where the file came from.
//! When two readings are both plausible it says so and keeps both, rather
//! than guessing.

use std::sync::Arc;

use chrono::Datelike;
use chrono::NaiveDate;
use openbudget_reader_client::ReceiptCodes;
use openbudget_api::receipt::MAX_RECEIPT_BYTES;

use super::import_csv;
use super::import_csv::Sniff;
use super::wallet_address;
use super::wallet_address::Address;
use super::wallet_address::Chain;
use super::wallet_address::Check;
use super::wallet_address::Problem;
use super::wallet_address::Secret;

/// The largest bank CSV the import reads.
pub(crate) const CSV_LIMIT: u64 = import_csv::MAX_CSV_BYTES as u64;
/// The largest receipt the server accepts.
pub(crate) const RECEIPT_LIMIT: u64 = MAX_RECEIPT_BYTES as u64;
/// The most a source reads of one file in the browser; anything larger is
/// judged by its name and type alone. Native mobile uses its own bounded
/// picker instead, because the bridge cannot carry 12 MB in one reply.
#[cfg_attr(not(all(target_arch = "wasm32", feature = "web")), allow(dead_code))]
pub(crate) const READ_LIMIT: u64 = RECEIPT_LIMIT;

/// What arrived: a file, or text pasted from the clipboard.
#[derive(Clone, Debug)]
#[cfg_attr(not(all(target_arch = "wasm32", feature = "web")), allow(dead_code))]
pub(crate) enum Incoming {
	File(IncomingFile),
	Text(String),
}

#[derive(Clone, Debug)]
pub(crate) struct IncomingFile {
	/// The name the host gave it, untrusted.
	pub(crate) name: String,
	/// The type the host claimed, if any.
	pub(crate) mime: Option<String>,
	pub(crate) size: u64,
	/// The contents, absent when the file is larger than [`READ_LIMIT`] or
	/// was copied to app storage by the native picker.
	pub(crate) bytes: Option<Arc<Vec<u8>>>,
	/// A native copy of a file too large for one bridge reply.
	pub(crate) staged: Option<StagedFile>,
	/// Values decoded by the native camera from these exact JPEG bytes.
	pub(crate) receipt_qr_codes: ReceiptCodes,
}

/// One file the native picker copied into app storage because its bytes
/// cannot cross the bridge in a single reply. The guest holds only a token,
/// the name, the type and the exact size until the upload starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StagedFile {
	pub(crate) name: String,
	pub(crate) mime: String,
	pub(crate) size: u64,
	pub(crate) token: String,
}

/// What OpenBudget made of what arrived. A closed set: every source
/// produces one of these, and the confirmation handles each.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Recognition {
	/// One reading the app is sure of.
	One(Reading),
	/// Two plausible readings, the likelier first. The person chooses.
	Either(Reading, Reading),
	/// A kind the app reads, but larger than it accepts.
	TooLarge { kind: Kind, size: u64, limit: u64 },
	/// A recovery phrase, a private key, or a transaction ID shaped like
	/// one. The text itself is not kept: only what kind it was.
	Secret(Secret),
	/// Nothing the app can use.
	Unusable(Unusable),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Reading {
	/// Bank transactions in CSV, ready for the import review.
	Statement(Statement),
	/// A receipt image or PDF, for the receipt review.
	Receipt(Receipt),
	/// Something financial the app cannot read yet.
	NotYet(NotYet),
	/// A wallet address whose checksum, where it has one, holds.
	Wallet(Address),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Statement {
	pub(crate) csv: Arc<str>,
	pub(crate) shape: Sniff,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Receipt {
	pub(crate) name: String,
	pub(crate) mime: &'static str,
	pub(crate) size: u64,
	/// The bytes, when they fit one bridge reply.
	pub(crate) bytes: Option<Arc<Vec<u8>>>,
	/// A native copy, when the bytes do not fit one bridge reply.
	pub(crate) staged: Option<StagedFile>,
	pub(crate) receipt_qr_codes: ReceiptCodes,
}

impl Receipt {
	/// The original's size, whether its bytes crossed the bridge or not.
	#[cfg_attr(not(test), allow(dead_code))]
	pub(crate) fn size(&self) -> u64 {
		self.bytes
			.as_ref()
			.map_or(self.size, |bytes| bytes.len() as u64)
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotYet {
	/// A bank statement saved as a PDF.
	StatementPdf,
	/// A picture of a list of transactions, such as a banking app.
	Screenshot,
	/// An Excel, Numbers or OpenDocument spreadsheet.
	Spreadsheet,
	/// OFX, QFX, QIF, MT940 or CAMT bank files.
	BankFile(&'static str),
	/// A photo in Apple's HEIC format.
	Heic,
	/// A saved email.
	Email,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
	Csv,
	Receipt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unusable {
	/// An empty file or blank text.
	Empty,
	/// A CSV with no rows under its header.
	NoRows,
	/// Text that is not saved as UTF-8.
	Encoding,
	/// Pasted text that is not a CSV.
	Text,
	/// A file of a kind the app has no use for.
	Unknown,
	/// Address-shaped text that cannot be watched: a typo, a test network,
	/// a whole key, or an exchange's tagged address.
	Address(Problem),
}

impl Recognition {
	/// The reading the confirmation acts on first.
	pub(crate) fn likely(&self) -> Option<&Reading> {
		match self {
			Self::One(reading) | Self::Either(reading, _) => Some(reading),
			Self::TooLarge { .. } | Self::Secret(_) | Self::Unusable(_) => None,
		}
	}
}

/// Decides what `incoming` is.
pub(crate) fn recognise(incoming: &Incoming) -> Recognition {
	match incoming {
		Incoming::Text(text) => recognise_text(text),
		Incoming::File(file) => recognise_file(file),
	}
}

fn recognise_text(text: &str) -> Recognition {
	if text.trim().is_empty() {
		return Recognition::Unusable(Unusable::Empty);
	}
	match wallet_address::check(text) {
		Some(Check::Address(address)) => return Recognition::One(Reading::Wallet(address)),
		Some(Check::Secret(secret)) => return Recognition::Secret(secret),
		Some(Check::Problem(problem)) => {
			return Recognition::Unusable(Unusable::Address(problem));
		}
		None => {}
	}
	match statement(text) {
		Some(statement) => Recognition::One(Reading::Statement(statement)),
		None => Recognition::Unusable(Unusable::Text),
	}
}

fn statement(text: &str) -> Option<Statement> {
	let shape = import_csv::sniff(text)?;
	Some(Statement {
		csv: Arc::from(text),
		shape,
	})
}

/// What a file's first bytes say it is.
#[derive(Clone, Copy, PartialEq)]
enum Magic {
	Pdf,
	Png,
	Jpeg,
	Heic,
	Zip,
	Ole,
}

fn magic(bytes: &[u8]) -> Option<Magic> {
	Some(if bytes.starts_with(b"%PDF-") {
		Magic::Pdf
	} else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
		Magic::Png
	} else if bytes.starts_with(b"\xff\xd8\xff") {
		Magic::Jpeg
	} else if bytes.get(4..8) == Some(b"ftyp".as_slice())
		&& matches!(
			bytes.get(8..12),
			Some(b"heic" | b"heix" | b"mif1" | b"heif")
		) {
		Magic::Heic
	} else if bytes.starts_with(b"PK\x03\x04") {
		Magic::Zip
	} else if bytes.starts_with(b"\xd0\xcf\x11\xe0") {
		Magic::Ole
	} else {
		return None;
	})
}

fn extension(name: &str) -> String {
	name.rsplit_once('.')
		.map(|(_, extension)| extension.to_ascii_lowercase())
		.unwrap_or_default()
}

fn named(name: &str, words: &[&str]) -> bool {
	let name = name.to_lowercase();
	words.iter().any(|word| name.contains(word))
}

const STATEMENT_WORDS: &[&str] = &["statement", "transactions", "account"];
const RECEIPT_WORDS: &[&str] = &["receipt", "invoice", "bill", "order"];
const SCREENSHOT_WORDS: &[&str] = &["screenshot", "screen shot", "screen_shot"];

fn recognise_file(file: &IncomingFile) -> Recognition {
	if file.size == 0 || file.bytes.as_ref().is_some_and(|bytes| bytes.is_empty()) {
		return Recognition::Unusable(Unusable::Empty);
	}
	let extension = extension(&file.name);
	let claimed = file
		.mime
		.as_deref()
		.unwrap_or_default()
		.to_ascii_lowercase();
	let found = file.bytes.as_deref().and_then(|bytes| magic(bytes));
	let too_large = |kind: Kind, limit: u64| {
		(file.size > limit).then_some(Recognition::TooLarge {
			kind,
			size: file.size,
			limit,
		})
	};

	let receipt = |mime: &'static str| {
		let staged = file.staged.clone().map(|staged| {
			// The native picker names the type; the copy itself is still
			// bounded and only uploaded after the person chooses to keep it.
			StagedFile {
				name: staged.name,
				mime: mime.to_owned(),
				size: staged.size,
				token: staged.token,
			}
		});
		if file.bytes.is_none() && staged.is_none() {
			return None;
		}
		Some(Reading::Receipt(Receipt {
			name: receipt_name(&file.name, mime),
			mime,
			size: file.size,
			bytes: file.bytes.clone(),
			staged,
			receipt_qr_codes: if found == Some(Magic::Jpeg) && file.bytes.is_some() {
				file.receipt_qr_codes.clone()
			} else {
				ReceiptCodes::default()
			},
		}))
	};
	let pdf = found == Some(Magic::Pdf)
		|| (found.is_none() && (extension == "pdf" || claimed == "application/pdf"));
	if pdf {
		if let Some(large) = too_large(Kind::Receipt, RECEIPT_LIMIT) {
			return large;
		}
		let Some(receipt) = receipt("application/pdf") else {
			return Recognition::Unusable(Unusable::Unknown);
		};
		if named(&file.name, RECEIPT_WORDS) {
			return Recognition::One(receipt);
		}
		if named(&file.name, STATEMENT_WORDS) {
			return Recognition::One(Reading::NotYet(NotYet::StatementPdf));
		}
		return Recognition::Either(receipt, Reading::NotYet(NotYet::StatementPdf));
	}
	let image = match found {
		Some(Magic::Png) => Some("image/png"),
		Some(Magic::Jpeg) => Some("image/jpeg"),
		None if matches!(extension.as_str(), "png") || claimed == "image/png" => Some("image/png"),
		None if matches!(extension.as_str(), "jpg" | "jpeg") || claimed == "image/jpeg" => {
			Some("image/jpeg")
		}
		_ => None,
	};
	if let Some(mime) = image {
		if let Some(large) = too_large(Kind::Receipt, RECEIPT_LIMIT) {
			return large;
		}
		let Some(receipt) = receipt(mime) else {
			return Recognition::Unusable(Unusable::Unknown);
		};
		return if named(&file.name, SCREENSHOT_WORDS) {
			Recognition::Either(receipt, Reading::NotYet(NotYet::Screenshot))
		} else {
			Recognition::One(receipt)
		};
	}
	if found == Some(Magic::Heic) || matches!(extension.as_str(), "heic" | "heif") {
		return Recognition::One(Reading::NotYet(NotYet::Heic));
	}
	if matches!(
		extension.as_str(),
		"xlsx" | "xls" | "xlsm" | "numbers" | "ods"
	) || claimed.contains("spreadsheet")
		|| claimed.contains("ms-excel")
	{
		return Recognition::One(Reading::NotYet(NotYet::Spreadsheet));
	}
	let bank_file = match extension.as_str() {
		"ofx" => Some("OFX"),
		"qfx" => Some("QFX"),
		"qif" => Some("QIF"),
		"mt940" | "sta" | "940" => Some("MT940"),
		"camt" | "camt053" => Some("CAMT"),
		_ => None,
	};
	if let Some(format) = bank_file {
		return Recognition::One(Reading::NotYet(NotYet::BankFile(format)));
	}
	if matches!(extension.as_str(), "eml" | "msg") || claimed == "message/rfc822" {
		return Recognition::One(Reading::NotYet(NotYet::Email));
	}
	if matches!(found, Some(Magic::Zip | Magic::Ole)) {
		return Recognition::Unusable(Unusable::Unknown);
	}
	let text_kind = matches!(extension.as_str(), "csv" | "txt")
		|| claimed.starts_with("text/")
		|| found.is_none();
	if !text_kind {
		return Recognition::Unusable(Unusable::Unknown);
	}
	let declared_csv = extension == "csv" || claimed == "text/csv";
	if declared_csv && let Some(large) = too_large(Kind::Csv, CSV_LIMIT) {
		return large;
	}
	let Some(bytes) = file.bytes.as_deref() else {
		return Recognition::Unusable(Unusable::Unknown);
	};
	let Ok(text) = std::str::from_utf8(bytes) else {
		return Recognition::Unusable(if declared_csv {
			Unusable::Encoding
		} else {
			Unusable::Unknown
		});
	};
	match statement(text) {
		Some(statement) => {
			if let Some(large) = too_large(Kind::Csv, CSV_LIMIT) {
				return large;
			}
			Recognition::One(Reading::Statement(statement))
		}
		None if declared_csv => Recognition::Unusable(Unusable::NoRows),
		None => Recognition::Unusable(Unusable::Unknown),
	}
}

/// A receipt's name as the receipt review shows it: no path, no control
/// characters, and a name even when the host gave none.
fn receipt_name(name: &str, mime: &str) -> String {
	let name: String = name
		.trim()
		.chars()
		.filter(|ch| !ch.is_control() && !matches!(ch, '/' | '\\'))
		.take(70)
		.collect();
	if name.is_empty() {
		let extension = match mime {
			"application/pdf" => "pdf",
			"image/png" => "png",
			_ => "jpg",
		};
		format!("Receipt.{extension}")
	} else {
		name
	}
}

/// The one sentence that says what was found.
pub(crate) fn sentence(recognition: &Recognition) -> String {
	match recognition {
		Recognition::One(reading) => reading_sentence(reading),
		Recognition::Either(Reading::Receipt(_), Reading::NotYet(NotYet::StatementPdf)) => {
			"This PDF could be a receipt or a bank statement.".into()
		}
		Recognition::Either(Reading::Receipt(_), Reading::NotYet(NotYet::Screenshot)) => {
			"This screenshot could be a receipt or a list of transactions.".into()
		}
		Recognition::Either(first, _) => reading_sentence(first),
		Recognition::TooLarge { kind, size, limit } => {
			let what = match kind {
				Kind::Csv => "Bank CSV files",
				Kind::Receipt => "Receipts",
			};
			format!(
				"This file is {}. {what} can be up to {}.",
				size_label(*size),
				size_label(*limit)
			)
		}
		Recognition::Unusable(Unusable::Empty) => "There's nothing in this to add.".into(),
		Recognition::Unusable(Unusable::NoRows) => "This CSV has no rows under its header.".into(),
		Recognition::Unusable(Unusable::Encoding) => {
			"This CSV isn't saved as UTF-8. Save it as UTF-8 and add it again.".into()
		}
		Recognition::Unusable(Unusable::Text) => {
			"That text isn't a bank CSV or a wallet address, so there's nothing to add.".into()
		}
		Recognition::Unusable(Unusable::Address(problem)) => problem_sentence(*problem),
		Recognition::Secret(secret) => secret_sentence(*secret).into(),
		Recognition::Unusable(Unusable::Unknown) => {
			"OpenBudget can't use this kind of file. Try a bank CSV, a receipt photo or a PDF."
				.into()
		}
	}
}

fn reading_sentence(reading: &Reading) -> String {
	match reading {
		Reading::Statement(statement) => statement_sentence(&statement.shape),
		Reading::Receipt(receipt) if receipt.mime == "application/pdf" => {
			"This looks like a receipt.".into()
		}
		Reading::Receipt(_) => "This looks like a photo of a receipt.".into(),
		Reading::NotYet(not_yet) => not_yet_sentence(*not_yet).into(),
		Reading::Wallet(address) => {
			match address.chain {
				Chain::Evm => EVM_ADDRESS.into(),
				chain => format!("This is {} address.", chain.a()),
			}
		}
	}
}

/// One EVM address works on Ethereum and every network built like it.
pub(crate) const EVM_ADDRESS: &str =
	"This address works on Ethereum and networks built like it, such as Base and Arbitrum.";

/// What the app says about a secret it was handed. It never repeats the
/// text, and says nothing was kept.
pub(crate) fn secret_sentence(secret: Secret) -> &'static str {
	match secret {
		Secret::RecoveryPhrase => {
			"That looks like a recovery phrase. OpenBudget never needs it, so it wasn't kept or sent. Don't share it with anyone."
		}
		Secret::PrivateKey => {
			"That looks like a private key. OpenBudget never needs it, so it wasn't kept or sent. Don't share it with anyone."
		}
		Secret::KeyOrTransaction => {
			"That's a private key or a transaction ID, not a wallet address. It wasn't kept or sent. OpenBudget never needs a private key."
		}
	}
}

fn problem_sentence(problem: Problem) -> String {
	match problem {
		Problem::Typo(Chain::Evm) => {
			"This looks like an Ethereum address, but a letter is in the wrong case, which means a character is wrong. Check it and try again.".into()
		}
		Problem::Typo(chain) => {
			format!(
				"This looks like {} address, but a character is wrong. Check it and try again.",
				chain.a()
			)
		}
		Problem::Testnet(chain) => {
			format!(
				"This is {} test-network address. OpenBudget only watches real wallets.",
				chain.a()
			)
		}
		Problem::ExtendedKey => {
			"This key stands for many Bitcoin addresses. OpenBudget can watch one address at a time so far, so paste one of them instead.".into()
		}
		Problem::TaggedXAddress => {
			"This address points at an account on an exchange. Paste your own XRP Ledger address instead.".into()
		}
	}
}

fn statement_sentence(shape: &Sniff) -> String {
	let rows = match shape.rows {
		1 => "1 row".to_owned(),
		rows => format!("{rows} rows"),
	};
	if !shape.named {
		return format!("This CSV has {rows}, but its columns need matching first.");
	}
	match shape.span {
		Some((first, last)) => {
			format!(
				"This looks like a bank statement with {rows}, {}.",
				span_label(first, last)
			)
		}
		None => format!("This looks like a bank statement with {rows}."),
	}
}

fn not_yet_sentence(not_yet: NotYet) -> &'static str {
	match not_yet {
		NotYet::StatementPdf => {
			"OpenBudget can't read bank statements in PDF yet. Export a CSV from your bank instead."
		}
		NotYet::Screenshot => {
			"OpenBudget can't read transactions from a screenshot yet. Export a CSV from your bank instead."
		}
		NotYet::Spreadsheet => {
			"OpenBudget can't read spreadsheets yet. Save it as a CSV and add that."
		}
		NotYet::BankFile("OFX") => {
			"OpenBudget can't read OFX files yet. Export a CSV from your bank instead."
		}
		NotYet::BankFile("QFX") => {
			"OpenBudget can't read QFX files yet. Export a CSV from your bank instead."
		}
		NotYet::BankFile("QIF") => {
			"OpenBudget can't read QIF files yet. Export a CSV from your bank instead."
		}
		NotYet::BankFile("MT940") => {
			"OpenBudget can't read MT940 files yet. Export a CSV from your bank instead."
		}
		NotYet::BankFile(_) => {
			"OpenBudget can't read this bank file yet. Export a CSV from your bank instead."
		}
		NotYet::Heic => "OpenBudget can't read HEIC photos yet. Save it as a JPEG and add that.",
		NotYet::Email => {
			"OpenBudget can't read emails yet. Save the receipt as a PDF or photo and add that."
		}
	}
}

/// "3 to 28 March", "28 February to 3 March", "28 December 2025 to 3
/// January 2026", or "on 3 March" for one day.
pub(crate) fn span_label(first: NaiveDate, last: NaiveDate) -> String {
	if let (Some(start), Some(end)) = (super::display::date(first), super::display::date(last)) {
		return if start == end {
			start
		} else {
			format!("{start} – {end}")
		};
	}
	if first == last {
		return format!("on {}", first.format("%-d %B"));
	}
	if first.year() != last.year() {
		return format!(
			"{} to {}",
			first.format("%-d %B %Y"),
			last.format("%-d %B %Y")
		);
	}
	if first.month() == last.month() {
		return format!("{} to {}", first.format("%-d"), last.format("%-d %B"));
	}
	format!("{} to {}", first.format("%-d %B"), last.format("%-d %B"))
}

/// A size as people read it: "820 KB", "6.2 MB".
pub(crate) fn size_label(bytes: u64) -> String {
	const MB: u64 = 1024 * 1024;
	if bytes >= MB {
		let tenths = (bytes * 10).div_ceil(MB);
		if tenths.is_multiple_of(10) {
			format!("{} MB", tenths / 10)
		} else {
			format!("{}.{} MB", tenths / 10, tenths % 10)
		}
	} else {
		format!("{} KB", bytes.div_ceil(1024).max(1))
	}
}

#[cfg(test)]
#[path = "intake_tests.rs"]
mod tests;
