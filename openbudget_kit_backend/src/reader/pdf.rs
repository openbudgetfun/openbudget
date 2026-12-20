use std::cell::RefCell;

use lopdf::Document;
use lopdf::LoadOptions;
use lopdf::Object;
use lopdf::ObjectId;
use lopdf::Stream;
use openbudget_reader_types::MAX_FILE_BYTES;
use openbudget_reader_types::ProblemCode;
use openbudget_reader_types::ProblemCode::*;

use super::prepare::MAX_TEXT_BYTES;
use super::prepare::read_text;

pub(super) const MAX_PDF_PAGES: usize = 20;
/// The pages of a scan the model sees. A longer scan is read from its start.
pub(super) const MAX_SCAN_READ_PAGES: usize = 4;
/// One scanned page's JPEG. The app's scanner writes pages well under this.
const MAX_SCAN_IMAGE_BYTES: usize = 4 * 1024 * 1024;
pub(super) const MAX_PDF_STREAM_BYTES: usize = 1024 * 1024;
const MAX_PDF_EXPANDED_BYTES: usize = 8 * 1024 * 1024;
const MAX_PDF_OBJECTS: usize = 5_000;
const MAX_XREF_BYTES: usize = 256 * 1024;

struct Budget {
	objects_left: usize,
	bytes_left: usize,
	/// Raw JPEG bytes still allowed through, or none when images are dropped.
	jpegs_left: Option<usize>,
	/// Set when a candidate scan JPEG exceeded its per-image or cumulative
	/// budget; enforced only if text extraction fails and we fall back to
	/// reading the PDF as a scan.
	jpeg_too_large: bool,
	error: Option<ProblemCode>,
}

// lopdf's synchronous object filter takes a function pointer. The budget is
// owned by this worker thread and taken back before returning from the load.
thread_local! {
	static LOAD_BUDGET: RefCell<Option<Budget>> = const { RefCell::new(None) };
}

/// What one bounded PDF parse yielded: extracted text across every page, or
/// the raw JPEG bytes of each scanned page when text is missing.
pub(super) enum ExtractedPdf {
	Text(String),
	ScannedPages(Vec<Vec<u8>>),
}

/// Parses and decompresses a PDF once, returning text when every page carries
/// readable text, or falling back directly to the already-loaded document's
/// scanned page JPEGs without parsing the PDF a second time.
pub(super) fn extract_pdf_or_scan(bytes: &[u8]) -> Result<ExtractedPdf, ProblemCode> {
	// The library decodes the single xref section before calling the filter.
	// Keep raw single-filter DCTDecode JPEGs within their own budget (they are
	// not expanded during load) so scanned PDFs never trigger a second parse.
	let (document, jpeg_too_large) =
		load(bytes, MAX_PDF_EXPANDED_BYTES - MAX_PDF_STREAM_BYTES, true)?;
	let pages = page_count(&document)?;
	match extract_text(&document, pages) {
		Ok(text) => Ok(ExtractedPdf::Text(text)),
		Err(UnreadableDocument) => {
			if jpeg_too_large {
				return Err(InputTooLarge);
			}
			extract_scanned_pages(&document).map(ExtractedPdf::ScannedPages)
		}
		Err(error) => Err(error),
	}
}

#[cfg(test)]
pub(super) fn extract_pdf(bytes: &[u8]) -> Result<String, ProblemCode> {
	// The library decodes the single xref section before calling the filter.
	extract_pdf_with_budget(bytes, MAX_PDF_EXPANDED_BYTES - MAX_PDF_STREAM_BYTES)
}

#[cfg(test)]
pub(super) fn extract_pdf_with_budget(
	bytes: &[u8],
	bytes_left: usize,
) -> Result<String, ProblemCode> {
	let (document, _) = load(bytes, bytes_left, false)?;
	let pages = page_count(&document)?;
	extract_text(&document, pages)
}

/// The text layer of each page of a receipt PDF of at most `max_pages`
/// pages, as the PDF draws it. A page without text comes back empty; the
/// caller decides what that means. Uses the same bounded load as the reader.
pub(super) fn page_texts(bytes: &[u8], max_pages: usize) -> Result<Vec<String>, ProblemCode> {
	let (document, _) = load(bytes, MAX_PDF_EXPANDED_BYTES - MAX_PDF_STREAM_BYTES, false)?;
	let pages = document.page_iter().take(max_pages + 1).count();
	if pages > max_pages {
		return Err(TooManyPages);
	}
	if pages == 0 {
		return Err(UnreadableDocument);
	}
	(1..=pages as u32)
		.map(|page| {
			document
				.extract_text_with_limit(&[page], MAX_PDF_STREAM_BYTES)
				.map_err(pdf_error)
		})
		.collect()
}

fn extract_text(document: &Document, pages: usize) -> Result<String, ProblemCode> {
	let mut text = String::new();
	for page in 1..=pages as u32 {
		let page = document
			.extract_text_with_limit(&[page], MAX_PDF_STREAM_BYTES)
			.map_err(pdf_error)?;
		let page = match read_text(page.as_bytes()) {
			Err(BlankInput) => return Err(UnreadableDocument),
			other => other?,
		};
		if text.len() + page.len() + 1 > MAX_TEXT_BYTES {
			return Err(InputTooLarge);
		}
		text.push_str(&page);
		text.push('\n');
	}
	Ok(text)
}

/// The JPEG of each scanned page, in page order, for a PDF with no text.
///
/// A phone scan is a PDF of photos: one JPEG image drawn over each page.
/// Only single-filter `DCTDecode` images are kept, so no image codec runs
/// inside the PDF parser; the bytes go through the same image checks as a
/// photo afterwards. Each page gives its largest JPEG. Pages without one are
/// skipped, and only the first [`MAX_SCAN_READ_PAGES`] pages with one count.
fn extract_scanned_pages(document: &Document) -> Result<Vec<Vec<u8>>, ProblemCode> {
	let mut pages = Vec::new();
	for (_, page) in document.get_pages().into_iter().take(MAX_PDF_PAGES) {
		let Ok(images) = document.get_page_images(page) else {
			continue;
		};
		let largest = images
			.iter()
			.filter(|image| {
				image.filters.as_deref() == Some(&["DCTDecode".to_owned()][..])
					&& image.content.starts_with(&[0xff, 0xd8, 0xff])
			})
			.max_by_key(|image| image.width.saturating_mul(image.height));
		if let Some(image) = largest {
			pages.push(image.content.to_vec());
			if pages.len() == MAX_SCAN_READ_PAGES {
				break;
			}
		}
	}
	if pages.is_empty() {
		return Err(UnreadableDocument);
	}
	Ok(pages)
}

/// Loads one bounded, unencrypted revision. With `keep_jpegs`, JPEG images
/// stay as their raw bytes; every other image is dropped while loading.
fn load(bytes: &[u8], bytes_left: usize, keep_jpegs: bool) -> Result<(Document, bool), ProblemCode> {
	if bytes.len() > MAX_FILE_BYTES {
		return Err(InputTooLarge);
	}
	let end = bytes.trim_ascii_end();
	if !bytes.starts_with(b"%PDF-") || !end.ends_with(b"%%EOF") {
		return Err(UnreadableDocument);
	}
	check_xref(end)?;
	LOAD_BUDGET.with_borrow_mut(|slot| {
		*slot = Some(Budget {
			objects_left: MAX_PDF_OBJECTS,
			bytes_left,
			jpegs_left: keep_jpegs.then_some(MAX_FILE_BYTES),
			jpeg_too_large: false,
			error: None,
		});
	});
	let loaded = Document::load_mem_with_options(
		bytes,
		LoadOptions {
			filter: Some(visit_object),
			strict: true,
			max_decompressed_size: Some(MAX_PDF_STREAM_BYTES),
			..LoadOptions::default()
		},
	);
	let mut budget = LOAD_BUDGET
		.with_borrow_mut(Option::take)
		.ok_or(UnreadableDocument)?;
	if let Some(error) = budget.error {
		return Err(error);
	}
	let mut document = loaded.map_err(pdf_error)?;
	if document.was_encrypted() || document.is_encrypted() {
		return Err(UnreadableDocument);
	}
	if document.reference_table.entries.len() > MAX_PDF_OBJECTS {
		return Err(InputTooLarge);
	}
	for object in document.objects.values_mut() {
		if let Ok(stream) = object.as_stream_mut()
			&& !stream.dict.has_type(b"ObjStm")
			&& !is_image(stream)
		{
			budget.expand(stream)?;
		}
	}
	Ok((document, budget.jpeg_too_large))
}

fn page_count(document: &Document) -> Result<usize, ProblemCode> {
	let pages = document.page_iter().take(MAX_PDF_PAGES + 1).count();
	if pages > MAX_PDF_PAGES {
		return Err(TooManyPages);
	}
	if pages == 0 {
		return Err(UnreadableDocument);
	}
	Ok(pages)
}

fn is_image(stream: &Stream) -> bool {
	stream
		.dict
		.get(b"Subtype")
		.and_then(Object::as_name)
		.is_ok_and(|name| name == b"Image")
}

fn is_jpeg(stream: &Stream) -> bool {
	stream
		.filters()
		.is_ok_and(|filters| filters.len() == 1 && filters[0] == b"DCTDecode")
}

fn pdf_error(error: lopdf::Error) -> ProblemCode {
	match error {
		lopdf::Error::Decompress(lopdf::DecompressError::MemoryLimitExceeded { .. }) => {
			InputTooLarge
		}
		_ => UnreadableDocument,
	}
}

// To keep decompression before the object filter bounded to one xref stream,
// accept one revision. Check names in the xref tail, decoding PDF name escapes
// so a hybrid table, older revision, or encryption cannot enter lopdf first.
fn check_xref(end: &[u8]) -> Result<(), ProblemCode> {
	let footer = &end[..end.len() - b"%%EOF".len()];
	let marker = footer
		.windows(b"startxref".len())
		.rposition(|bytes| bytes == b"startxref")
		.ok_or(UnreadableDocument)?;
	let offset = std::str::from_utf8(footer[marker + b"startxref".len()..].trim_ascii())
		.ok()
		.and_then(|value| value.parse::<usize>().ok())
		.ok_or(UnreadableDocument)?;
	let xref = footer.get(offset..marker).ok_or(UnreadableDocument)?;
	if xref.len() > MAX_XREF_BYTES {
		return Err(InputTooLarge);
	}
	for name in xref.split(|&byte| byte == b'/').skip(1) {
		let name = name
			.split(|byte| byte.is_ascii_whitespace() || b"()<>[]{}%\0".contains(byte))
			.next()
			.unwrap_or_default();
		let mut decoded = [0; 8];
		let mut index = 0;
		let mut tail = name;
		while !tail.is_empty() && index < decoded.len() {
			let (byte, rest) = match tail {
				[b'#', high, low, rest @ ..] => {
					let Some(high) = char::from(*high).to_digit(16) else {
						break;
					};
					let Some(low) = char::from(*low).to_digit(16) else {
						break;
					};
					((high * 16 + low) as u8, rest)
				}
				[byte, rest @ ..] => (*byte, rest),
				[] => break,
			};
			decoded[index] = byte;
			index += 1;
			tail = rest;
		}
		if tail.is_empty() && matches!(&decoded[..index], b"Prev" | b"XRefStm" | b"Encrypt") {
			return Err(UnreadableDocument);
		}
	}
	Ok(())
}

impl Budget {
	fn expand(&mut self, stream: &mut Stream) -> Result<(), ProblemCode> {
		if let Ok(filters) = stream.filters()
			&& filters.len() > 1
		{
			return Err(UnreadableDocument);
		}
		let data = stream
			.get_plain_content_with_limit(self.bytes_left.min(MAX_PDF_STREAM_BYTES))
			.map_err(pdf_error)?;
		self.bytes_left -= data.len();
		stream.set_plain_content(data);
		Ok(())
	}

	fn visit(&mut self, object: &mut Object) -> Result<bool, ProblemCode> {
		self.objects_left = self.objects_left.checked_sub(1).ok_or(InputTooLarge)?;
		if let Ok(stream) = object.as_stream_mut() {
			// When retaining scan candidates during a single-pass PDF load,
			// keep only raw single-filter JPEGs within their own budget. If a
			// JPEG exceeds the scan budget, record it and drop the image so a
			// text PDF with a large embedded photo still succeeds as text.
			if is_image(stream) {
				let Some(jpegs_left) = self.jpegs_left.as_mut() else {
					return Ok(false);
				};
				if !is_jpeg(stream) {
					return Ok(false);
				}
				if stream.content.len() > MAX_SCAN_IMAGE_BYTES {
					self.jpeg_too_large = true;
					return Ok(false);
				}
				let Some(remaining) = jpegs_left.checked_sub(stream.content.len()) else {
					self.jpeg_too_large = true;
					return Ok(false);
				};
				*jpegs_left = remaining;
				return Ok(true);
			}
			if stream.dict.has_type(b"ObjStm") {
				self.expand(stream)?;
			}
		}
		Ok(true)
	}
}

fn visit_object(id: ObjectId, object: &mut Object) -> Option<(ObjectId, Object)> {
	LOAD_BUDGET.with_borrow_mut(|slot| {
		let budget = slot.as_mut()?;
		if budget.error.is_some() {
			return None;
		}
		match budget.visit(object) {
			Ok(true) => Some((id, object.clone())),
			Ok(false) => None,
			Err(error) => {
				budget.error = Some(error);
				None
			}
		}
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn load_filter_charges_object_streams_before_the_parser_expands_them() {
		let object_stream = || {
			Object::Stream(Stream::new(
				lopdf::dictionary! { "Type" => "ObjStm" },
				b"0 0 null".to_vec(),
			))
		};
		LOAD_BUDGET.with_borrow_mut(|slot| {
			*slot = Some(Budget {
				objects_left: 5,
				bytes_left: 12,
				jpegs_left: None,
				jpeg_too_large: false,
				error: None,
			});
		});
		assert!(visit_object((1, 0), &mut object_stream()).is_some());
		assert!(visit_object((2, 0), &mut object_stream()).is_none());
		assert_eq!(
			LOAD_BUDGET.with_borrow_mut(Option::take).unwrap().error,
			Some(InputTooLarge)
		);
	}

	#[test]
	fn resource_budget_counts_plain_streams_and_objects() {
		let mut budget = Budget {
			objects_left: 1,
			bytes_left: 5,
			jpegs_left: None,
			jpeg_too_large: false,
			error: None,
		};
		let stream = || Stream::new(Default::default(), b"abc".to_vec());
		assert_eq!(budget.expand(&mut stream()), Ok(()));
		assert_eq!(budget.expand(&mut stream()), Err(InputTooLarge));
		assert_eq!(budget.visit(&mut Object::Null), Ok(true));
		assert_eq!(budget.visit(&mut Object::Null), Err(InputTooLarge));
	}

	#[test]
	fn xref_policy_rejects_incremental_hybrid_and_encrypted_trailers() {
		for entry in ["", "/P#72ev 0", "/XRefStm 0", "/Encrypt 1 0 R"] {
			let end = format!("xref\ntrailer << {entry} >>\nstartxref\n0\n%%EOF");
			assert_eq!(
				check_xref(end.as_bytes()),
				if entry.is_empty() {
					Ok(())
				} else {
					Err(UnreadableDocument)
				}
			);
		}
	}
}
