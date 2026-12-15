use std::io::Cursor;
use std::io::Read;
use std::io::Write;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use ProblemCode::*;
use axum::body::Bytes;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use image::ImageDecoder;
use image::ImageError;
use image::ImageFormat;
use image::ImageReader;
use image::Limits;
use image::Rgb;
use image::RgbImage;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use openbudget_intake::Intake;
use openbudget_intake::sentence;
use openbudget_intake::shorthand;
use openbudget_reader_types::Context;
use openbudget_reader_types::Input;
use openbudget_reader_types::MAX_FILE_BYTES;
use openbudget_reader_types::MediaType;
use openbudget_reader_types::ProblemCode;
use openbudget_reader_types::ReceiptCodes;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::time::timeout;

use super::pdf::ExtractedPdf;
use super::pdf::extract_pdf_or_scan;

pub(super) const MAX_TEXT_BYTES: usize = 64 * 1024;
pub(super) const MAX_PROMPT_BYTES: usize = 4096;
const MAX_IMAGE_REPLY_BYTES: usize = 8 * 1024 * 1024;
const MAX_IMAGE_PIXELS: u64 = 12_000_000;
const MAX_IMAGE_SIDE: u32 = 6000;
const MODEL_IMAGE_SIDE: u32 = 1600;
const MODEL_JPEG_QUALITY: u8 = 85;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_SIGNATURE: &[u8] = &[0xff, 0xd8, 0xff];
const WEBP_RIFF: &[u8] = b"RIFF";
const WEBP_TAG: &[u8] = b"WEBP";

pub const DOCUMENT_WORKER_ARGUMENT: &str = "--reader-document-worker";

/// The binary formats the worker accepts. WebP is only reachable through a
/// kept-inbox reference, never through the public file declaration.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Format {
	Pdf,
	Png,
	Jpeg,
	Webp,
}

impl Format {
	fn from_media(mime: MediaType) -> Option<Self> {
		match mime {
			MediaType::Pdf => Some(Self::Pdf),
			MediaType::Png => Some(Self::Png),
			MediaType::Jpeg => Some(Self::Jpeg),
			MediaType::Text => None,
		}
	}
}

pub(super) enum Evidence {
	Sentence(String),
	Document(String),
	/// A normalized, model-sized JPEG sent to the vision provider.
	Jpeg {
		bytes: Bytes,
		receipt_qr_codes: ReceiptCodes,
		/// The back of the same letter, prepared the same way.
		back: Option<Bytes>,
	},
	/// The pages of a scanned PDF, each a model-sized JPEG, in page order.
	Pages(Vec<Bytes>),
}

pub(super) async fn prepare(input: Input, executable: PathBuf) -> Result<Evidence, ProblemCode> {
	match input {
		Input::Text { text } => read_text(text.as_bytes()).map(Evidence::Sentence),
		Input::File {
			mime,
			data,
			receipt_qr_codes,
			back: Some(back),
		} => {
			if !mime.is_photo() || !back.mime.is_photo() {
				return Err(TypeMismatch);
			}
			if !receipt_qr_codes.is_empty() {
				return Err(InvalidRequest);
			}
			if data.len() + back.data.len() > MAX_FILE_BYTES.div_ceil(3) * 4 + 4 {
				return Err(InputTooLarge);
			}
			let back_mime = back.mime;
			let (front, back) = tokio::task::spawn_blocking(move || {
				Ok::<_, ProblemCode>((prepare_file(mime, data)?, prepare_file(back_mime, back.data)?))
			})
			.await
			.map_err(|_| UnreadableDocument)??;
			let (File::Binary(front), File::Binary(back)) = (front, back) else {
				return Err(TypeMismatch);
			};
			if front.len() + back.len() > MAX_FILE_BYTES {
				return Err(InputTooLarge);
			}
			let front_format = Format::from_media(mime).ok_or(TypeMismatch)?;
			let back_format = Format::from_media(back_mime).ok_or(TypeMismatch)?;
			let (front, back) = tokio::try_join!(
				read_in_worker(
					executable.clone(),
					front_format,
					&front,
					ReceiptCodes::default(),
				),
				read_in_worker(executable, back_format, &back, ReceiptCodes::default()),
			)?;
			match (front, back) {
				(
					Evidence::Jpeg {
						bytes,
						receipt_qr_codes,
						..
					},
					Evidence::Jpeg { bytes: back, .. },
				) => {
					Ok(Evidence::Jpeg {
						bytes,
						receipt_qr_codes,
						back: Some(back),
					})
				}
				_ => Err(UnreadableDocument),
			}
		}
		Input::File {
			mime,
			data,
			receipt_qr_codes,
			back: None,
		} => {
			let file = tokio::task::spawn_blocking(move || prepare_file(mime, data))
				.await
				.map_err(|_| UnreadableDocument)??;
			match file {
				File::Prepared(evidence) => Ok(evidence),
				File::Binary(bytes) => {
					let format = Format::from_media(mime).ok_or(TypeMismatch)?;
					read_in_worker(executable, format, &bytes, receipt_qr_codes).await
				}
			}
		}
		// A receipt reference is resolved to bytes by the service before
		// preparation, so this layer never sees the id.
		Input::Receipt { .. } => Err(InvalidRequest),
	}
}

/// Prepares a scan fetched from the budget's private inbox. This is the one
/// path that accepts WebP; the bytes are sniffed and bounded here rather than
/// trusted from the caller or the storage response.
pub(super) async fn prepare_kept(
	bytes: Vec<u8>,
	receipt_qr_codes: ReceiptCodes,
	executable: PathBuf,
) -> Result<Evidence, ProblemCode> {
	if bytes.len() > MAX_FILE_BYTES {
		return Err(InputTooLarge);
	}
	if bytes.is_empty() {
		return Err(BlankInput);
	}
	let format = sniff_format(&bytes).ok_or(UnreadableDocument)?;
	read_in_worker(executable, format, &bytes, receipt_qr_codes).await
}

enum File {
	Prepared(Evidence),
	Binary(Vec<u8>),
}

fn prepare_file(mime: MediaType, data: String) -> Result<File, ProblemCode> {
	if data.len() > MAX_FILE_BYTES.div_ceil(3) * 4 {
		return Err(InputTooLarge);
	}
	let bytes = STANDARD.decode(data).map_err(|_| InvalidRequest)?;
	if bytes.len() > MAX_FILE_BYTES {
		return Err(InputTooLarge);
	}
	if bytes.is_empty() {
		return Err(BlankInput);
	}
	let detected = sniff(&bytes).ok_or(TypeMismatch)?;
	if detected != mime {
		return Err(TypeMismatch);
	}
	match mime {
		MediaType::Text => Ok(File::Prepared(Evidence::Document(read_text(&bytes)?))),
		_ => Ok(File::Binary(bytes)),
	}
}

fn sniff(bytes: &[u8]) -> Option<MediaType> {
	if bytes.starts_with(PNG_SIGNATURE) {
		return Some(MediaType::Png);
	}
	if bytes.starts_with(JPEG_SIGNATURE) {
		return Some(MediaType::Jpeg);
	}
	if bytes.starts_with(b"%PDF-") {
		return Some(MediaType::Pdf);
	}
	let text = std::str::from_utf8(bytes).ok()?;
	text.chars().all(is_text_char).then_some(MediaType::Text)
}

/// Sniffs the binary formats the worker accepts, including the durable WebP
/// a kept receipt can hold. The RIFF length must match the file exactly so a
/// polyglot cannot hide data after the image.
fn sniff_format(bytes: &[u8]) -> Option<Format> {
	if bytes.starts_with(PNG_SIGNATURE) {
		return Some(Format::Png);
	}
	if bytes.starts_with(JPEG_SIGNATURE) {
		return Some(Format::Jpeg);
	}
	if bytes.starts_with(b"%PDF-") {
		return Some(Format::Pdf);
	}
	let riff = bytes.get(..12)?;
	if &riff[..4] == WEBP_RIFF && &riff[8..] == WEBP_TAG {
		let declared = u32::from_le_bytes(riff[4..8].try_into().ok()?) as usize;
		if declared.checked_add(8) == Some(bytes.len()) {
			return Some(Format::Webp);
		}
	}
	None
}

fn is_text_char(character: char) -> bool {
	!character.is_control() || matches!(character, '\n' | '\r' | '\t' | '\x0c')
}

pub(super) fn read_text(bytes: &[u8]) -> Result<String, ProblemCode> {
	if bytes.len() > MAX_TEXT_BYTES {
		return Err(InputTooLarge);
	}
	let text = std::str::from_utf8(bytes).map_err(|_| UnreadableDocument)?;
	let text = text.trim_start_matches('\u{feff}').trim();
	if !text.chars().all(is_text_char) {
		return Err(UnreadableDocument);
	}
	if !text.chars().any(char::is_alphanumeric) {
		return Err(BlankInput);
	}
	Ok(text.to_owned())
}

fn png_for_decode(bytes: &[u8]) -> Result<Vec<u8>, ProblemCode> {
	let mut chunks = &bytes[PNG_SIGNATURE.len()..];
	let mut sanitized = PNG_SIGNATURE.to_vec();
	while let Some(header) = chunks.get(..8) {
		let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
		let chunk_type = &header[4..8];
		let end = length.checked_add(12).ok_or(UnreadableDocument)?;
		let chunk = chunks.get(..end).ok_or(UnreadableDocument)?;
		chunks = &chunks[end..];
		match chunk_type {
			b"acTL" => return Err(UnreadableDocument),
			b"IEND" if length == 0 && chunks.is_empty() => {
				sanitized.extend_from_slice(chunk);
				return Ok(sanitized);
			}
			b"IEND" => return Err(UnreadableDocument),
			b"tRNS" => sanitized.extend_from_slice(chunk),
			b"eXIf" if length <= 64 * 1024 => sanitized.extend_from_slice(chunk),
			// Keep critical image chunks. Compressed text and ICC metadata
			// are irrelevant to OCR and must not reach the decoder.
			kind if kind[0].is_ascii_uppercase() => sanitized.extend_from_slice(chunk),
			_ => {}
		}
	}
	Err(UnreadableDocument)
}

fn image_error(error: ImageError) -> ProblemCode {
	match error {
		ImageError::Limits(_) => InputTooLarge,
		_ => UnreadableDocument,
	}
}

fn image_dimensions(width: u32, height: u32) -> Result<(), ProblemCode> {
	if width > MAX_IMAGE_SIDE
		|| height > MAX_IMAGE_SIDE
		|| u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS
	{
		return Err(InputTooLarge);
	}
	Ok(())
}

fn normalize_image(bytes: &[u8], format: ImageFormat) -> Result<Vec<u8>, ProblemCode> {
	let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
	let mut limits = Limits::default();
	limits.max_image_width = Some(MAX_IMAGE_SIDE);
	limits.max_image_height = Some(MAX_IMAGE_SIDE);
	limits.max_alloc = Some(128 * 1024 * 1024);
	reader.limits(limits);
	let mut decoder = reader.into_decoder().map_err(image_error)?;
	let (width, height) = decoder.dimensions();
	image_dimensions(width, height)?;
	let orientation = decoder.orientation().map_err(image_error)?;
	let mut image = image::DynamicImage::from_decoder(decoder).map_err(image_error)?;
	image.apply_orientation(orientation);
	// Downscale to model bounds first (before flattening alpha) so 12MP inputs
	// never allocate full-resolution RGBA/RGB copies only to discard them.
	let image = if image.width().max(image.height()) > MODEL_IMAGE_SIDE {
		let max = image.width().max(image.height());
		let width = (image.width() * MODEL_IMAGE_SIDE / max).max(1);
		let height = (image.height() * MODEL_IMAGE_SIDE / max).max(1);
		image.resize_exact(width, height, FilterType::Triangle)
	} else {
		image
	};
	let rgb = if image.color().has_alpha() {
		let rgba = image.into_rgba8();
		let mut rgb = RgbImage::new(rgba.width(), rgba.height());
		for (pixel, source) in rgb.pixels_mut().zip(rgba.pixels()) {
			let [r, g, b, alpha] = source.0;
			let alpha = u16::from(alpha);
			*pixel = Rgb([r, g, b]
				.map(|channel| ((u16::from(channel) * alpha + 255 * (255 - alpha)) / 255) as u8));
		}
		rgb
	} else {
		image.into_rgb8()
	};
	if rgb
		.pixels()
		.next()
		.is_none_or(|first| rgb.pixels().all(|pixel| pixel == first))
	{
		return Err(BlankInput);
	}

	// Encode prepared images as quality-85 JPEG instead of PNG: produces
	// 10–20× smaller LLM payloads, encodes ~10× faster, and prevents
	// prematurely hitting MAX_SCAN_REPLY_BYTES on multi-page PDF scans.
	let mut out = Vec::new();
	let mut encoder = JpegEncoder::new_with_quality(&mut out, MODEL_JPEG_QUALITY);
	encoder.encode_image(&rgb).map_err(|_| UnreadableDocument)?;
	Ok(out)
}

/// What the worker read: a PDF's text or one image, or a scan's pages.
#[derive(Debug, PartialEq)]
enum Worked {
	One(Vec<u8>),
	Pages(Vec<Vec<u8>>),
}

/// The most JPEG bytes the worker returns for one scan's pages together.
const MAX_SCAN_REPLY_BYTES: usize = MAX_IMAGE_REPLY_BYTES - 1024;

fn read_binary(bytes: &[u8]) -> Result<Worked, ProblemCode> {
	match sniff_format(bytes) {
		// A PDF without text on every page is read as a scan: its page
		// photos, through the same checks as any photo, without parsing
		// the PDF a second time.
		Some(Format::Pdf) => match extract_pdf_or_scan(bytes)? {
			ExtractedPdf::Text(text) => Ok(Worked::One(text.into_bytes())),
			ExtractedPdf::ScannedPages(jpegs) => read_scan(jpegs),
		},
		_ => read_one(bytes).map(Worked::One),
	}
}

fn read_scan(jpegs: Vec<Vec<u8>>) -> Result<Worked, ProblemCode> {
	let mut pages = Vec::new();
	let mut total = 0;
	let mut blank = false;
	for jpeg in jpegs {
		let page = match normalize_image(&jpeg, ImageFormat::Jpeg) {
			Err(BlankInput) => {
				blank = true;
				continue;
			}
			other => other?,
		};
		total += page.len() + 4;
		if total > MAX_SCAN_REPLY_BYTES {
			// The pages read so far still describe the document.
			if pages.is_empty() {
				return Err(InputTooLarge);
			}
			break;
		}
		pages.push(page);
	}
	match pages.len() {
		0 if blank => Err(BlankInput),
		0 => Err(UnreadableDocument),
		_ => Ok(Worked::Pages(pages)),
	}
}

fn read_one(bytes: &[u8]) -> Result<Vec<u8>, ProblemCode> {
	match sniff_format(bytes) {
		Some(Format::Png) => normalize_image(&png_for_decode(bytes)?, ImageFormat::Png),
		Some(Format::Jpeg) if bytes.ends_with(&[0xff, 0xd9]) => {
			normalize_image(bytes, ImageFormat::Jpeg)
		}
		Some(Format::Webp) => normalize_image(bytes, ImageFormat::WebP),
		_ => Err(UnreadableDocument),
	}
}

async fn read_in_worker(
	executable: PathBuf,
	format: Format,
	bytes: &[u8],
	receipt_qr_codes: ReceiptCodes,
) -> Result<Evidence, ProblemCode> {
	// A PDF may come back as text or, for a scan, as its pages.
	let reply_limit = MAX_IMAGE_REPLY_BYTES + 1;
	let mut command = Command::new(executable);
	command.arg(DOCUMENT_WORKER_ARGUMENT);
	let output =
		Bytes::from(run_worker(command, bytes, reply_limit, Duration::from_secs(10)).await?);
	match output.split_first() {
		Some((2, _)) if format == Format::Pdf => {
			decode_pages(&output.slice(1..))
				.map(Evidence::Pages)
				.ok_or(UnreadableDocument)
		}
		Some((0, document)) if format == Format::Pdf && document.len() > MAX_TEXT_BYTES => {
			Err(InputTooLarge)
		}
		Some((0, document)) if format == Format::Pdf => {
			std::str::from_utf8(document)
				.map(|text| Evidence::Document(text.to_owned()))
				.map_err(|_| UnreadableDocument)
		}
		Some((0, _)) => {
			Ok(Evidence::Jpeg {
				bytes: output.slice(1..),
				receipt_qr_codes,
				back: None,
			})
		}
		Some((1, failure)) => Err(serde_json::from_slice(failure).map_err(|_| UnreadableDocument)?),
		_ => Err(UnreadableDocument),
	}
}

async fn run_worker(
	mut command: Command,
	bytes: &[u8],
	reply_limit: usize,
	deadline: Duration,
) -> Result<Vec<u8>, ProblemCode> {
	let mut process = command
		.env_clear()
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::null())
		.kill_on_drop(true)
		.spawn()
		.map_err(|_| ServiceUnavailable)?;
	let mut stdin = process.stdin.take().ok_or(ServiceUnavailable)?;
	let stdout = process.stdout.take().ok_or(ServiceUnavailable)?;
	let (_, output, status) = timeout(deadline, async {
		tokio::try_join!(
			async move {
				stdin
					.write_all(bytes)
					.await
					.map_err(|_| UnreadableDocument)?;
				stdin.shutdown().await.map_err(|_| UnreadableDocument)
			},
			async move {
				let mut output = Vec::new();
				stdout
					.take(reply_limit as u64 + 1)
					.read_to_end(&mut output)
					.await
					.map_err(|_| UnreadableDocument)?;
				if output.len() > reply_limit {
					return Err(InputTooLarge);
				}
				Ok(output)
			},
			async { process.wait().await.map_err(|_| UnreadableDocument) },
		)
	})
	.await
	.map_err(|_| TimedOut)??;
	if !status.success() {
		return Err(UnreadableDocument);
	}
	Ok(output)
}

#[cfg(unix)]
fn apply_worker_limits() -> std::io::Result<()> {
	use rlimit::Resource;
	let limits = [
		(Resource::CPU, 6, 8),
		(Resource::CORE, 0, 0),
		(Resource::NOFILE, 32, 32),
		#[cfg(target_os = "linux")]
		(Resource::AS, 384 * 1024 * 1024, 384 * 1024 * 1024),
	];
	for (resource, soft_cap, hard_cap) in limits {
		let (soft, hard) = resource.get()?;
		resource.set(soft.min(soft_cap), hard.min(hard_cap))?;
	}
	Ok(())
}

/// Internal parser process. Its standard input and output are private pipes.
pub fn run_document_worker() -> std::io::Result<()> {
	#[cfg(unix)]
	apply_worker_limits()?;

	let mut bytes = Vec::new();
	std::io::stdin()
		.take(MAX_FILE_BYTES as u64 + 1)
		.read_to_end(&mut bytes)?;
	let result = if bytes.len() > MAX_FILE_BYTES {
		Err(InputTooLarge)
	} else {
		read_binary(&bytes)
	};
	let mut stdout = std::io::stdout().lock();
	match result {
		Ok(Worked::One(bytes)) => {
			stdout.write_all(&[0])?;
			stdout.write_all(&bytes)?;
		}
		Ok(Worked::Pages(pages)) => {
			stdout.write_all(&encode_pages(&pages))?;
		}
		Err(code) => {
			stdout.write_all(&[1])?;
			serde_json::to_writer(&mut stdout, &code)?;
		}
	}
	stdout.flush()
}

/// The worker's reply for a scan: tag 2, a page count, then each page's
/// length (u32, little endian) and JPEG bytes.
fn encode_pages(pages: &[Vec<u8>]) -> Vec<u8> {
	let mut reply = vec![2, pages.len() as u8];
	for page in pages {
		reply.extend_from_slice(&(page.len() as u32).to_le_bytes());
		reply.extend_from_slice(page);
	}
	reply
}

/// Reads [`encode_pages`] after its tag. Every page must be a JPEG and the
/// reply must end exactly after the last one.
fn decode_pages(reply: &Bytes) -> Option<Vec<Bytes>> {
	let (&count, _) = reply.split_first()?;
	let count = usize::from(count);
	if !(1..=super::pdf::MAX_SCAN_READ_PAGES).contains(&count) {
		return None;
	}
	let mut offset = 1;
	let mut pages = Vec::with_capacity(count);
	for _ in 0..count {
		let length = reply.get(offset..offset + 4)?;
		let length = u32::from_le_bytes(length.try_into().ok()?) as usize;
		offset += 4;
		let end = offset.checked_add(length)?;
		let page = reply.get(offset..end)?;
		if !page.starts_with(JPEG_SIGNATURE) {
			return None;
		}
		pages.push(reply.slice(offset..end));
		offset = end;
	}
	(offset == reply.len()).then_some(pages)
}

/// Reads a typed sentence without the model, with the same reader the app
/// uses on every keystroke (`openbudget_intake::shorthand`). Only one
/// confident outflow in the budget's currency is read here; everything
/// else falls through to the model.
pub(super) fn parse_sentence(text: &str, context: &Context) -> Option<Intake> {
	let categories: Vec<_> = context
		.categories
		.iter()
		.map(|category| sentence::Name::new(category.id.to_string(), category.name.clone()))
		.collect();
	let accounts: Vec<_> = context
		.accounts
		.iter()
		.map(|account| {
			sentence::AccountName {
				id: account.id.to_string(),
				name: account.name.clone(),
				currency: context.currency.as_str().to_owned(),
			}
		})
		.collect();
	let reading = sentence::Context {
		today: context.today.naive(),
		currency: context.currency.as_str(),
		categories: &categories,
		accounts: &accounts,
		payees: &[],
	};
	shorthand::read(text, context.currency, &reading)
}

#[cfg(test)]
pub(super) mod tests {
	use image::GenericImageView;
	use lopdf::Document;
	use lopdf::Object;
	use lopdf::Stream;
	use lopdf::dictionary;
	use openbudget_intake::Direction;
	use serde_json::json;

	use super::super::pdf::MAX_PDF_PAGES;
	use super::super::pdf::MAX_PDF_STREAM_BYTES;
	use super::super::pdf::extract_pdf;
	use super::*;

	/// What the worker read from one image or text PDF.
	fn read_binary(bytes: &[u8]) -> Result<Vec<u8>, ProblemCode> {
		match super::read_binary(bytes)? {
			Worked::One(bytes) => Ok(bytes),
			Worked::Pages(_) => panic!("read a single document as pages"),
		}
	}

	/// A PDF written by the app's scanner, one photo of each size per page.
	pub(in super::super) fn scanned_pdf(sizes: &[(u32, u32)]) -> Vec<u8> {
		scanned_pdf_of(sizes, |x, y, width, height| {
			if y > height / 3 && y < height / 2 && x > width / 8 {
				Rgb([20, 20, 20])
			} else {
				Rgb([250, 248, 240])
			}
		})
	}

	fn scanned_pdf_of(
		sizes: &[(u32, u32)],
		pixel: impl Fn(u32, u32, u32, u32) -> Rgb<u8>,
	) -> Vec<u8> {
		let mut scan = openbudget_scan::Scan::new();
		for &(width, height) in sizes {
			let image = RgbImage::from_fn(width, height, |x, y| pixel(x, y, width, height));
			let mut jpeg = Cursor::new(Vec::new());
			image.write_to(&mut jpeg, ImageFormat::Jpeg).unwrap();
			scan.push(openbudget_scan::Page::new(jpeg.into_inner()).unwrap())
				.unwrap();
		}
		scan.pdf(Some("Scan")).unwrap()
	}

	#[test]
	fn a_scanned_pdf_reads_as_its_first_pages_in_order() {
		let Worked::Pages(pages) = super::read_binary(&scanned_pdf(&[(40, 60), (60, 40)])).unwrap()
		else {
			panic!("a scan reads as pages");
		};
		let sizes: Vec<_> = pages
			.iter()
			.map(|jpeg| {
				assert!(jpeg.starts_with(JPEG_SIGNATURE));
				image::load_from_memory(jpeg).unwrap().dimensions()
			})
			.collect();
		assert_eq!(sizes, [(40, 60), (60, 40)]);

		let long = scanned_pdf(&[(10, 10), (11, 11), (12, 12), (13, 13), (14, 14), (15, 15)]);
		let Worked::Pages(pages) = super::read_binary(&long).unwrap() else {
			panic!("a scan reads as pages");
		};
		assert_eq!(pages.len(), super::super::pdf::MAX_SCAN_READ_PAGES);
		assert_eq!(
			image::load_from_memory(&pages[3]).unwrap().dimensions(),
			(13, 13)
		);
	}

	#[test]
	fn a_blank_scan_says_so_and_blank_pages_are_skipped() {
		let blank = scanned_pdf_of(&[(20, 20), (20, 20)], |_, _, _, _| Rgb([255, 255, 255]));
		assert_eq!(super::read_binary(&blank), Err(BlankInput));

		let mut scan = openbudget_scan::Scan::new();
		for page in [blank_jpeg(), text_jpeg()] {
			scan.push(openbudget_scan::Page::new(page).unwrap())
				.unwrap();
		}
		let Worked::Pages(pages) = super::read_binary(&scan.pdf(None).unwrap()).unwrap() else {
			panic!("a scan reads as pages");
		};
		assert_eq!(pages.len(), 1);
	}

	fn blank_jpeg() -> Vec<u8> {
		let mut jpeg = Cursor::new(Vec::new());
		RgbImage::from_pixel(16, 16, Rgb([255, 255, 255]))
			.write_to(&mut jpeg, ImageFormat::Jpeg)
			.unwrap();
		jpeg.into_inner()
	}

	fn text_jpeg() -> Vec<u8> {
		let mut jpeg = Cursor::new(Vec::new());
		RgbImage::from_fn(16, 16, |x, _| {
			if x < 8 {
				Rgb([0, 0, 0])
			} else {
				Rgb([255, 255, 255])
			}
		})
		.write_to(&mut jpeg, ImageFormat::Jpeg)
		.unwrap();
		jpeg.into_inner()
	}

	#[test]
	fn a_pdf_without_text_or_photos_stays_unreadable() {
		// Images that are not JPEGs never reach the image decoder.
		let mut pdf = Document::with_version("1.4");
		let pages_id = pdf.new_object_id();
		let image = pdf.add_object(Stream::new(
			dictionary! {
				"Type" => "XObject", "Subtype" => "Image", "Width" => 1, "Height" => 1,
				"ColorSpace" => "DeviceGray", "BitsPerComponent" => 8,
			},
			vec![0],
		));
		let contents = pdf.add_object(Stream::new(
			dictionary! {},
			b"q 1 0 0 1 0 0 cm /I Do Q".to_vec(),
		));
		let page = pdf.add_object(dictionary! {
			"Type" => "Page", "Parent" => pages_id, "Contents" => contents,
			"Resources" => dictionary! { "XObject" => dictionary! { "I" => image } },
		});
		pdf.objects.insert(
			pages_id,
			Object::Dictionary(
				dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 },
			),
		);
		let catalog = pdf.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
		pdf.trailer.set("Root", catalog);
		let mut bytes = Vec::new();
		pdf.save_to(&mut bytes).unwrap();
		assert_eq!(super::read_binary(&bytes), Err(UnreadableDocument));
	}

	#[test]
	fn page_replies_round_trip_and_reject_anything_else() {
		let jpeg = |byte: u8| [JPEG_SIGNATURE, &[byte]].concat();
		let pages = vec![jpeg(1), jpeg(2)];
		let reply = encode_pages(&pages);
		assert_eq!(reply[0], 2);
		let decoded = decode_pages(&Bytes::from(reply[1..].to_vec())).unwrap();
		assert_eq!(decoded, [Bytes::from(jpeg(1)), Bytes::from(jpeg(2))]);

		for malformed in [
			vec![],
			vec![0],
			vec![5],
			[&[1u8, 10, 0, 0, 0][..], &jpeg(1)].concat(),
			[&[1u8, 1, 0, 0, 0][..], b"x"].concat(),
			[&[1u8, PNG_SIGNATURE.len() as u8, 0, 0, 0][..], PNG_SIGNATURE].concat(),
			[&reply[1..], b"!"].concat(),
		] {
			assert_eq!(
				decode_pages(&Bytes::from(malformed.clone())),
				None,
				"{malformed:?}"
			);
		}
	}

	fn context(currency: &str) -> Context {
		serde_json::from_value(json!({
			"currency": currency, "locale": "en-GB", "today": "2026-01-01"
		}))
		.unwrap()
	}

	#[cfg(unix)]
	#[test]
	fn worker_limits_are_installed_in_a_child() {
		use rlimit::Resource;
		const CHILD: &str = "OPENBUDGET_TEST_WORKER_LIMITS";
		if std::env::var_os(CHILD).is_some() {
			apply_worker_limits().unwrap();
			let (soft, hard) = Resource::CPU.get().unwrap();
			assert!(soft <= 6 && hard <= 8);
			assert_eq!(Resource::CORE.get().unwrap(), (0, 0));
			assert!(Resource::NOFILE.get_hard().unwrap() <= 32);
			#[cfg(target_os = "linux")]
			assert!(Resource::AS.get_hard().unwrap() <= 384 * 1024 * 1024);
			return;
		}
		let output = std::process::Command::new(std::env::current_exe().unwrap())
			.env_clear()
			.env(CHILD, "1")
			.args([
				"--exact",
				"reader::prepare::tests::worker_limits_are_installed_in_a_child",
			])
			.output()
			.unwrap();
		assert!(
			output.status.success(),
			"{}",
			String::from_utf8_lossy(&output.stdout)
		);
		assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
	}

	#[test]
	fn sentence_amounts_and_dates_are_exact() {
		for (sentence, minor, date) in [
			("coffee 4.50", 450, "2026-01-01"),
			("coffee £4.50", 450, "2026-01-01"),
			("coffee £ 4.50", 450, "2026-01-01"),
			("coffee 4,50 today", 450, "2026-01-01"),
			("paid rent 900 yesterday", 90_000, "2025-12-31"),
			("coffee 4.5", 450, "2026-01-01"),
		] {
			let result = parse_sentence(sentence, &context("GBP")).unwrap();
			assert_eq!(result.total.unwrap().minor, minor, "{sentence}");
			assert_eq!(serde_json::to_value(result.date).unwrap(), date);
			assert_eq!(result.rows[0].direction, Direction::Outflow);
			result.validate().unwrap();
		}
		assert_eq!(
			parse_sentence("coffee ¥450", &context("JPY"))
				.unwrap()
				.total
				.unwrap()
				.minor,
			450
		);
	}

	#[test]
	fn sentence_parser_defers_ambiguous_amounts_dates_and_intent() {
		for sentence in [
			"perhaps the plumber will charge 50 or 60",
			"refund 4.50",
			"coffee $4.50",
			"paid rent USD 900",
			"credit 20",
			"maybe 20",
			"coffee 1,234",
			"coffee 1,234.56",
			"coffee 09.00 tomorrow",
			"coffee 4.50 and tea 2",
			"coffee 0",
			"paid invoice 20",
			"paid 2",
			"coffee 90071992547410",
			"coffee -2.50",
			"coffee 4.50\n",
		] {
			assert!(
				parse_sentence(sentence, &context("GBP")).is_none(),
				"{sentence}"
			);
		}
	}

	#[test]
	fn sniff_requires_matching_supported_bytes() {
		assert!(matches!(
			prepare_file(MediaType::Pdf, STANDARD.encode(b"Plain text")),
			Err(TypeMismatch)
		));
		assert!(matches!(
			prepare_file(MediaType::Text, STANDARD.encode(b"PK\x03\x04 archive")),
			Err(TypeMismatch)
		));
		assert!(matches!(
			prepare_file(MediaType::Jpeg, STANDARD.encode(PNG_SIGNATURE)),
			Err(TypeMismatch)
		));
		assert!(matches!(
			prepare_file(MediaType::Png, STANDARD.encode(b"")),
			Err(BlankInput)
		));
		assert!(matches!(
			prepare_file(
				MediaType::Text,
				STANDARD.encode(vec![b'a'; MAX_FILE_BYTES + 1])
			),
			Err(InputTooLarge)
		));
		assert!(matches!(
			prepare_file(MediaType::Text, STANDARD.encode(b"\xef\xbb\xbf \r\n\t")),
			Err(BlankInput)
		));
	}

	#[test]
	fn images_are_decoded_checked_and_sent_as_jpeg() {
		let mut image = RgbImage::from_pixel(2, 2, Rgb([255, 255, 255]));
		let mut png = Cursor::new(Vec::new());
		image.write_to(&mut png, ImageFormat::Png).unwrap();
		assert_eq!(read_binary(png.get_ref()), Err(BlankInput));

		image.put_pixel(0, 0, Rgb([0, 0, 0]));
		let mut jpeg = Cursor::new(Vec::new());
		image.write_to(&mut jpeg, ImageFormat::Jpeg).unwrap();
		let image = read_binary(jpeg.get_ref()).unwrap();
		assert!(image.starts_with(JPEG_SIGNATURE));
		assert!(image.ends_with(&[0xff, 0xd9]));
		let mut polyglot = image;
		polyglot.extend_from_slice(b"PK\x03\x04 archive");
		assert_eq!(read_binary(&polyglot), Err(UnreadableDocument));
	}

	fn webp_fixture(width: u32, height: u32) -> Vec<u8> {
		let mut pixels = Vec::with_capacity((width * height * 3) as usize);
		for index in 0..(width * height) {
			let value = if index == 0 { 0 } else { 255 };
			pixels.extend_from_slice(&[value, value, value]);
		}
		let mut webp = Vec::new();
		image_webp::WebPEncoder::new(&mut webp)
			.encode(&pixels, width, height, image_webp::ColorType::Rgb8)
			.unwrap();
		webp
	}

	fn lossy_webp_fixture(width: u32, height: u32) -> Vec<u8> {
		let mut pixels = vec![255_u8; (width * height * 3) as usize];
		pixels[..3].copy_from_slice(&[0, 0, 0]);
		let mut webp = Vec::new();
		let mut encoder = image_webp::WebPEncoder::new(&mut webp);
		let mut params = image_webp::EncoderParams::default();
		params.use_lossy = true;
		params.lossy_quality = 80;
		encoder.set_params(params);
		encoder
			.encode(&pixels, width, height, image_webp::ColorType::Rgb8)
			.unwrap();
		webp
	}

	#[test]
	fn lossy_webp_from_the_durable_encoder_is_accepted() {
		let webp = lossy_webp_fixture(24, 16);
		assert_eq!(sniff_format(&webp), Some(Format::Webp));
		let jpeg = read_binary(&webp).unwrap();
		assert!(jpeg.starts_with(JPEG_SIGNATURE));
		assert_eq!(
			image::load_from_memory(&jpeg)
				.unwrap()
				.into_rgb8()
				.dimensions(),
			(24, 16)
		);
	}

	#[test]
	fn durable_webp_is_decoded_and_sent_to_the_provider_as_jpeg() {
		let webp = webp_fixture(2, 1);
		assert_eq!(sniff_format(&webp), Some(Format::Webp));
		// The public file contract cannot smuggle WebP past its declaration.
		assert_eq!(sniff(&webp), None);
		let jpeg = read_binary(&webp).unwrap();
		assert!(jpeg.starts_with(JPEG_SIGNATURE));
		let decoded = image::load_from_memory(&jpeg).unwrap().into_rgb8();
		assert_eq!(decoded.dimensions(), (2, 1));
		assert!(decoded.get_pixel(0, 0).0.iter().all(|&channel| channel < 64));
		assert!(decoded.get_pixel(1, 0).0.iter().all(|&channel| channel > 192));

		let mut trailing = webp;
		trailing.push(0);
		assert_eq!(read_binary(&trailing), Err(UnreadableDocument));
	}

	#[test]
	fn image_dimension_limits_apply_before_full_decode() {
		let image = RgbImage::new(MAX_IMAGE_SIDE + 1, 1);
		let mut png = Cursor::new(Vec::new());
		image.write_to(&mut png, ImageFormat::Png).unwrap();
		assert_eq!(read_binary(png.get_ref()), Err(InputTooLarge));
		assert_eq!(image_dimensions(4000, 3001), Err(InputTooLarge));
		assert_eq!(image_dimensions(4000, 3000), Ok(()));
	}

	#[test]
	fn png_filters_irrelevant_metadata_and_rejects_animated_images() {
		let mut image = RgbImage::new(2, 1);
		image.put_pixel(1, 0, Rgb([255, 255, 255]));
		let mut png = Cursor::new(Vec::new());
		image.write_to(&mut png, ImageFormat::Png).unwrap();
		let png = png.into_inner();
		for kind in [b"zTXt", b"iCCP", b"iTXt", b"acTL"] {
			let mut with_metadata = png.clone();
			// This opaque ancillary payload must never reach the decoder.
			let chunk: Vec<_> = [0, 0, 0, 1]
				.into_iter()
				.chain(*kind)
				.chain([42, 0, 0, 0, 0])
				.collect();
			with_metadata.splice(33..33, chunk);
			if kind == b"acTL" {
				assert_eq!(read_binary(&with_metadata), Err(UnreadableDocument));
			} else {
				assert_eq!(
					read_binary(&with_metadata).unwrap(),
					read_binary(&png).unwrap()
				);
			}
		}
	}

	#[cfg(unix)]
	#[tokio::test]
	async fn worker_output_limit_accepts_exact_length_and_rejects_extra_bytes() {
		for (limit, expected) in [(4, Ok(b"ping".to_vec())), (3, Err(InputTooLarge))] {
			let mut worker = Command::new("/bin/sh");
			worker.args(["-c", "printf ping"]);
			assert_eq!(
				run_worker(worker, b"", limit, Duration::from_secs(2)).await,
				expected
			);
		}
	}

	fn pdf_document(contents: Vec<Vec<u8>>) -> Document {
		let mut pdf = Document::with_version("1.4");
		let pages_id = pdf.new_object_id();
		let pages = contents.len();
		let font = pdf.add_object(
			dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" },
		);
		let resources = pdf.add_object(dictionary! { "Font" => dictionary! { "F1" => font } });
		let page_ids: Vec<_> = contents
			.into_iter()
			.map(|contents| {
				let mut stream = Stream::new(dictionary! {}, contents);
				stream.compress().unwrap();
				let stream = pdf.add_object(stream);
				Object::Reference(pdf.add_object(dictionary! {
					"Type" => "Page", "Parent" => pages_id, "Resources" => resources, "Contents" => stream,
					"MediaBox" => vec![0.into(), 0.into(), 300.into(), 300.into()],
				}))
			})
			.collect();
		pdf.objects.insert(
			pages_id,
			dictionary! { "Type" => "Pages", "Kids" => page_ids, "Count" => pages as i64 }.into(),
		);
		let catalog = pdf.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
		pdf.trailer.set("Root", catalog);
		pdf
	}

	fn save_pdf(mut pdf: Document) -> Vec<u8> {
		let mut bytes = Vec::new();
		pdf.save_to(&mut bytes).unwrap();
		bytes
	}

	fn pdf(pages: usize, contents: Vec<u8>) -> Vec<u8> {
		save_pdf(pdf_document(vec![contents; pages]))
	}

	#[test]
	fn pdf_text_is_extracted_and_scans_fail_honestly() {
		let document = pdf(
			2,
			b"BT /F1 12 Tf 12 240 Td (Synthetic receipt 4.50) Tj ET".to_vec(),
		);
		assert_eq!(
			extract_pdf(&document).unwrap(),
			"Synthetic receipt 4.50\nSynthetic receipt 4.50\n"
		);
		let blank = pdf(1, b"q Q".to_vec());
		assert_eq!(extract_pdf(&blank), Err(UnreadableDocument));
		let mut polyglot = document;
		polyglot.extend_from_slice(b"PK\x03\x04");
		assert_eq!(extract_pdf(&polyglot), Err(UnreadableDocument));
	}

	#[test]
	fn pdf_rejects_page_overflow_and_compressed_stream_bombs() {
		let many_pages = pdf(MAX_PDF_PAGES + 1, b"BT /F1 12 Tf (Receipt) Tj ET".to_vec());
		assert_eq!(extract_pdf(&many_pages), Err(TooManyPages));
		let bomb = pdf(1, vec![b' '; 4 * MAX_PDF_STREAM_BYTES]);
		assert!(bomb.len() < 10_000);
		assert_eq!(extract_pdf(&bomb), Err(InputTooLarge));
	}
	#[test]
	fn pdf_rejects_encryption_mixed_scans_and_excess_cumulative_text() {
		use lopdf::EncryptionState;
		use lopdf::EncryptionVersion;
		use lopdf::Permissions;
		let content = b"BT /F1 12 Tf (Receipt) Tj ET".to_vec();
		for password in ["", "synthetic-user-password"] {
			let mut document = pdf_document(vec![content.clone()]);
			document.trailer.set(
				"ID",
				vec![
					Object::string_literal("sample-id"),
					Object::string_literal("sample-id"),
				],
			);
			let state = EncryptionState::try_from(EncryptionVersion::V2 {
				document: &document,
				key_length: 128,
				owner_password: "synthetic-owner-password",
				user_password: password,
				permissions: Permissions::all(),
			})
			.unwrap();
			document.encrypt(&state).unwrap();
			assert_eq!(extract_pdf(&save_pdf(document)), Err(UnreadableDocument));
		}
		let mixed = save_pdf(pdf_document(vec![content.clone(), b"q Q".to_vec()]));
		assert_eq!(extract_pdf(&mixed), Err(UnreadableDocument));
		let page = format!("BT /F1 12 Tf ({}) Tj ET", "Receipt ".repeat(3_000));
		assert_eq!(extract_pdf(&pdf(3, page.into_bytes())), Err(InputTooLarge));

		let mut modern = Vec::new();
		pdf_document(vec![content])
			.save_with_options(
				&mut modern,
				lopdf::SaveOptions::builder()
					.use_object_streams(true)
					.use_xref_streams(true)
					.max_objects_per_stream(1)
					.build(),
			)
			.unwrap();
		assert_eq!(extract_pdf(&modern).unwrap(), "Receipt\n");
		let document = Document::load_mem(&modern).unwrap();
		let sizes: Vec<_> = document
			.objects
			.values()
			.filter_map(|object| {
				let stream = object.as_stream().ok()?;
				stream
					.dict
					.has_type(b"ObjStm")
					.then(|| stream.get_plain_content().unwrap().len())
			})
			.collect();
		assert!(sizes.len() > 1);
		let largest_stream = *sizes.iter().max().unwrap();
		assert_eq!(
			super::super::pdf::extract_pdf_with_budget(&modern, largest_stream),
			Err(InputTooLarge)
		);
	}

	#[test]
	fn image_output_is_oriented_flattened_resized_and_stripped() {
		use image::ImageEncoder;
		// Little-endian TIFF orientation 6 (rotate clockwise).
		let exif = b"II\x2A\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
		let pixels = [0, 0, 0, 255, 255, 0, 255, 0];
		let mut source = Vec::new();
		let mut encoder = image::codecs::png::PngEncoder::new(&mut source);
		encoder.set_exif_metadata(exif.to_vec()).unwrap();
		encoder
			.write_image(&pixels, 2, 1, image::ExtendedColorType::Rgba8)
			.unwrap();
		let encoded = read_binary(&source).unwrap();
		assert!(source.windows(4).any(|chunk| chunk == b"eXIf"));
		assert!(encoded.starts_with(JPEG_SIGNATURE));
		assert!(!encoded.windows(4).any(|chunk| chunk == b"eXIf"));
		assert!(!encoded.windows(4).any(|chunk| chunk == b"Exif"));
		let normalized = image::load_from_memory(&encoded).unwrap().into_rgb8();
		assert_eq!(normalized.dimensions(), (1, 2));
		// Transparent magenta flattened onto white decodes bright across all
		// three RGB channels (including green), while opaque black stays dark.
		assert!(normalized.get_pixel(0, 0).0.iter().all(|&channel| channel < 64));
		assert!(normalized.get_pixel(0, 1).0.iter().all(|&channel| channel > 192));

		let mut large = RgbImage::new(1601, 3);
		large.put_pixel(500, 1, Rgb([255, 255, 255]));
		let mut png = Cursor::new(Vec::new());
		large.write_to(&mut png, ImageFormat::Png).unwrap();
		let resized = read_binary(png.get_ref()).unwrap();
		assert!(resized.starts_with(JPEG_SIGNATURE));
		assert_eq!(image::load_from_memory(&resized).unwrap().width(), 1600);

		let mut jpeg = Cursor::new(Vec::new());
		normalized.write_to(&mut jpeg, ImageFormat::Jpeg).unwrap();
		let mut jpeg = jpeg.into_inner();
		jpeg.extend_from_slice(b"synthetic trailer");
		assert_eq!(read_binary(&jpeg), Err(UnreadableDocument));
	}

	#[cfg(unix)]
	#[tokio::test]
	async fn worker_timeout_reaps_the_child_and_nonzero_exit_fails() {
		let mut worker = Command::new("/bin/sh");
		worker.args(["-c", "exit 2"]);
		assert_eq!(
			run_worker(worker, b"", 32, Duration::from_secs(2)).await,
			Err(UnreadableDocument)
		);
		let dir = tempfile::tempdir().unwrap();
		let pid_path = dir.path().join("pid");
		let mut worker = Command::new("/bin/sh");
		worker
			.args([
				"-c",
				r#"printf '%s' "$$" > "$1"; exec /bin/sleep 30"#,
				"test-worker",
			])
			.arg(&pid_path);
		assert_eq!(
			run_worker(worker, b"", 32, Duration::from_millis(600)).await,
			Err(TimedOut)
		);
		let pid = std::fs::read_to_string(&pid_path).unwrap();
		timeout(Duration::from_secs(3), async {
			loop {
				let exists = Command::new("/bin/kill")
					.arg("-0")
					.arg(&pid)
					.stdout(Stdio::null())
					.stderr(Stdio::null())
					.status()
					.await
					.unwrap()
					.success();
				if !exists {
					break;
				}
				tokio::time::sleep(Duration::from_millis(20)).await;
			}
		})
		.await
		.unwrap();
	}
}
