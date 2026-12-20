//! `receipt_extractor_test.dart`. The earlier tests that drew text on a
//! picture checked OCR and the field rules together; here the field rules
//! run on the same printed lines, and the picture itself is shown to fail
//! closed, because this server reads no photos.

use super::extract::Extraction;
use super::extract::extract_receipt;
use super::extract::read_fields;
use super::*;

async fn read(bytes: Vec<u8>, mime: &str, base: &str) -> Result<Extraction, String> {
	extract_receipt(bytes, mime, base).await.map_err(|e| e.0)
}

async fn read_pdf(bytes: Vec<u8>, base: &str) -> Extraction {
	read(bytes, "application/pdf", base).await.unwrap()
}

const UNAVAILABLE: &str = "Receipt recognition is unavailable for photos and scanned pages on this server. Enter the details yourself.";

/// Text pages with real text streams, and JPEG-backed scanned pages, as the
/// earlier `_pdf` builder made them.
fn pages_pdf(text_pages: &[&[&str]], scans: &[RgbImage], page_width: u32, page_height: u32) -> Vec<u8> {
	let mut objects: Vec<Vec<u8>> = vec![vec![], vec![], vec![]];
	let mut page_ids = Vec::new();
	let add = |objects: &mut Vec<Vec<u8>>, object: Vec<u8>| {
		objects.push(object);
		objects.len()
	};
	for lines in text_pages {
		let top = page_height - 52;
		let mut commands = format!("BT /F1 16 Tf 50 {top} Td 26 TL ");
		for line in *lines {
			let escaped = line.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)");
			commands.push_str(&format!("({escaped}) Tj T* "));
		}
		commands.push_str("ET");
		let contents = add(&mut objects, stream("", commands.as_bytes()));
		let page = add(
			&mut objects,
			format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_width} {page_height}] /Resources << /Font << /F1 3 0 R >> >> /Contents {contents} 0 R >>").into_bytes(),
		);
		page_ids.push(page);
	}
	for scan in scans {
		let picture = add(
			&mut objects,
			stream(
				&format!(
					"/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode",
					scan.width(),
					scan.height()
				),
				&jpeg(scan, 95),
			),
		);
		let draw = format!("q {} 0 0 {} 0 0 cm /Scan Do Q", scan.width(), scan.height());
		let contents = add(&mut objects, stream("", draw.as_bytes()));
		let page = add(
			&mut objects,
			format!(
				"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /XObject << /Scan {picture} 0 R >> >> /Contents {contents} 0 R >>",
				scan.width(),
				scan.height()
			)
			.into_bytes(),
		);
		page_ids.push(page);
	}
	let kids: Vec<_> = page_ids.iter().map(|id| format!("{id} 0 R")).collect();
	objects[0] = b"<< /Type /Catalog /Pages 2 0 R >>".to_vec();
	objects[1] = format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), page_ids.len()).into_bytes();
	objects[2] = b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec();
	pdf(&objects)
}

fn text_pages(pages: &[&[&str]]) -> Vec<u8> {
	pages_pdf(pages, &[], 612, 792)
}

/// A white picture, as the earlier `_picture` drew before its text.
fn picture() -> RgbImage {
	RgbImage::from_pixel(1100, 700, Rgb([255, 255, 255]))
}

fn png_header(width: u32, height: u32) -> Vec<u8> {
	let mut bytes = vec![137, 80, 78, 71, 13, 10, 26, 10];
	bytes.extend_from_slice(&13u32.to_be_bytes());
	bytes.extend_from_slice(&0x4948_4452u32.to_be_bytes());
	bytes.extend_from_slice(&width.to_be_bytes());
	bytes.extend_from_slice(&height.to_be_bytes());
	bytes.extend_from_slice(&[8, 0, 0, 0, 0, 0, 0, 0, 0]);
	bytes
}

#[tokio::test]
async fn reads_a_png_receipts_lines_with_explicit_net_and_vat() {
	let receipt = read_fields(
		"Linden Market\nDate: 2026-11-29\nPaper notebook\nNet: GBP 41.25\nVAT: GBP 8.25\nTotal: GBP 49.50\n",
		"EUR",
	);
	assert_eq!(receipt.supplier.as_deref(), Some("Linden Market"));
	assert_eq!(receipt.date.as_deref(), Some("2026-11-29"));
	assert_eq!(receipt.currency_code.as_deref(), Some("GBP"));
	assert_eq!(receipt.net_minor, Some(4125));
	assert_eq!(receipt.tax_minor, Some(825));
	assert_eq!(receipt.total_minor, Some(4950));
	assert!(receipt.lines.contains(&"Paper notebook".to_owned()));
	assert!(receipt.raw_text.contains("Paper notebook\n"));
	// PARITY-SEAM: the picture itself needs OCR.
	assert_eq!(read(png(&picture()), "image/png", "EUR").await.unwrap_err(), UNAVAILABLE);
}

#[tokio::test]
async fn reads_jpeg_lines_and_keeps_explicitly_printed_zero_tax() {
	let receipt = read_fields(
		"Beacon Books\nDate: 29 November 2026\nNet: CAD 18.00\nVAT: CAD 0.00\nTotal: CAD 18.00\n",
		"GBP",
	);
	assert_eq!(receipt.supplier.as_deref(), Some("Beacon Books"));
	assert_eq!(receipt.date.as_deref(), Some("2026-11-29"));
	assert_eq!(receipt.currency_code.as_deref(), Some("CAD"));
	assert_eq!(receipt.net_minor, Some(1800));
	assert_eq!(receipt.tax_minor, Some(0));
	assert_eq!(receipt.total_minor, Some(1800));
	assert_eq!(read(jpeg(&picture(), 90), "image/jpeg", "GBP").await.unwrap_err(), UNAVAILABLE);
}

#[tokio::test]
async fn reads_durable_webp_lines() {
	let receipt = read_fields("Juniper Market\nDate: 2026-12-01\nNet: GBP 20.00\nTotal: GBP 24.00\n", "GBP");
	assert_eq!(receipt.supplier.as_deref(), Some("Juniper Market"));
	assert_eq!(receipt.date.as_deref(), Some("2026-12-01"));
	assert_eq!(receipt.currency_code.as_deref(), Some("GBP"));
	assert_eq!(receipt.net_minor, Some(2000));
	assert_eq!(receipt.total_minor, Some(2400));
	let mut webp = Vec::new();
	image::DynamicImage::ImageRgb8(picture())
		.write_to(&mut Cursor::new(&mut webp), image::ImageFormat::WebP)
		.unwrap();
	assert_eq!(read(webp, "image/webp", "GBP").await.unwrap_err(), UNAVAILABLE);
}

#[tokio::test]
async fn reads_text_layer_pdf_pages_in_document_order() {
	let receipt = read_pdf(
		text_pages(&[
			&["Merchant: Alder Supplies", "Date: 13/11/2026", "Map and compass"],
			&["Subtotal: EUR 28,40", "VAT (10%): EUR 2,84", "Total: EUR 31,24"],
		]),
		"GBP",
	)
	.await;
	assert_eq!(receipt.supplier.as_deref(), Some("Alder Supplies"));
	assert_eq!(receipt.date.as_deref(), Some("2026-11-13"));
	assert_eq!(receipt.currency_code.as_deref(), Some("EUR"));
	assert_eq!(receipt.net_minor, Some(2840));
	assert_eq!(receipt.tax_minor, Some(284));
	assert_eq!(receipt.total_minor, Some(3124));
	let map = receipt.lines.iter().position(|l| l == "Map and compass").unwrap();
	let total = receipt.lines.iter().position(|l| l == "Total: EUR 31,24").unwrap();
	assert!(map < total);
	assert_eq!(receipt.raw_text.split('\u{c}').filter(|page| !page.trim().is_empty()).count(), 2);
}

#[tokio::test]
async fn a_scanned_page_after_a_searchable_page_fails_closed() {
	// The fields the earlier server found once OCR read the second page.
	let receipt = read_fields(
		"Willow Cafe\nDate: 2026-11-30\nLunch\n\u{c}Net: EUR 10.00\nVAT: EUR 1.90\nTotal: EUR 11.90\n",
		"GBP",
	);
	assert_eq!(receipt.supplier.as_deref(), Some("Willow Cafe"));
	assert_eq!(receipt.date.as_deref(), Some("2026-11-30"));
	assert_eq!(receipt.currency_code.as_deref(), Some("EUR"));
	assert_eq!(receipt.net_minor, Some(1000));
	assert_eq!(receipt.tax_minor, Some(190));
	assert_eq!(receipt.total_minor, Some(1190));
	assert!(receipt.raw_text.split('\u{c}').nth(1).unwrap().contains("Total: EUR 11.90"));
	// PARITY-SEAM: the scanned page needs OCR.
	let bytes = pages_pdf(&[&["Willow Cafe", "Date: 2026-11-30", "Lunch"]], &[picture()], 612, 792);
	assert_eq!(read(bytes, "application/pdf", "GBP").await.unwrap_err(), UNAVAILABLE);
}

#[tokio::test]
async fn a_pdf_whose_only_page_is_a_scan_fails_closed() {
	let receipt = read_fields("Juniper Cafe\nDate: 2026-11-28\nTotal: EUR 27.08\n", "GBP");
	assert_eq!(receipt.supplier.as_deref(), Some("Juniper Cafe"));
	assert_eq!(receipt.date.as_deref(), Some("2026-11-28"));
	assert_eq!(receipt.total_minor, Some(2708));
	assert_eq!(receipt.tax_minor, None);
	assert_eq!(receipt.net_minor, None);
	let bytes = pages_pdf(&[], &[picture()], 612, 792);
	assert_eq!(read(bytes, "application/pdf", "GBP").await.unwrap_err(), UNAVAILABLE);
}

#[tokio::test]
async fn requires_currency_evidence_and_never_infers_absent_fields() {
	let receipt = read_pdf(text_pages(&[&["RECEIPT", "Total: 23.62", "Tax rate: 20%"]]), "GBP").await;
	assert_eq!(receipt.supplier, None);
	assert_eq!(receipt.date, None);
	assert_eq!(receipt.currency_code, None);
	assert_eq!(receipt.total_minor, None);
	assert_eq!(receipt.tax_minor, None);
	assert_eq!(receipt.net_minor, None);
	assert!(receipt.raw_text.contains("Total: 23.62"));
}

#[tokio::test]
async fn uses_the_base_currency_only_for_a_matching_ambiguous_symbol() {
	let bytes = text_pages(&[&["Alder Supplies", "Total: $19.40"]]);
	let matched = read_pdf(bytes.clone(), "CAD").await;
	let unmatched = read_pdf(bytes, "GBP").await;
	assert_eq!(matched.currency_code.as_deref(), Some("CAD"));
	assert_eq!(matched.total_minor, Some(1940));
	assert_eq!(unmatched.currency_code, None);
	assert_eq!(unmatched.total_minor, None);
}

#[tokio::test]
async fn reads_total_paid_with_subtotal_and_vat() {
	let receipt = read_pdf(
		text_pages(&[&["Paper Kite Cafe", "SUBTOTAL  20.00 GBP", "VAT 4.00 GBP", "TOTAL PAID  24.00 GBP"]]),
		"GBP",
	)
	.await;
	assert_eq!(receipt.currency_code.as_deref(), Some("GBP"));
	assert_eq!(receipt.net_minor, Some(2000));
	assert_eq!(receipt.tax_minor, Some(400));
	assert_eq!(receipt.total_minor, Some(2400));
}

#[tokio::test]
async fn withholds_ambiguous_dates_suppliers_and_differing_totals() {
	let receipt = read_pdf(
		text_pages(&[&[
			"Merchant: Alder Supplies",
			"Supplier: Birch Supplies",
			"Date: 02/03/2026",
			"VAT: 20%",
			"Total paid: GBP 13.00",
			"Amount due: GBP 15.00",
		]]),
		"GBP",
	)
	.await;
	assert_eq!(receipt.supplier, None);
	assert_eq!(receipt.date, None);
	assert_eq!(receipt.currency_code.as_deref(), Some("GBP"));
	assert_eq!(receipt.tax_minor, None);
	assert_eq!(receipt.total_minor, None);
}

#[tokio::test]
async fn withholds_amounts_when_their_printed_currencies_conflict() {
	let receipt = read_pdf(text_pages(&[&["Alder Supplies", "Currency: GBP", "Total: USD 20.00"]]), "GBP").await;
	assert_eq!(receipt.currency_code, None);
	assert_eq!(receipt.total_minor, None);
}

#[tokio::test]
async fn uses_exact_zero_three_and_four_place_currency_precision() {
	let jpy = read_pdf(text_pages(&[&["Alder Supplies", "Total: JPY 12,345", "VAT: JPY 1.50"]]), "GBP").await;
	let kwd = read_pdf(text_pages(&[&["Alder Supplies", "Total: KWD 0.125", "VAT: KWD 1.234"]]), "GBP").await;
	let clf = read_pdf(text_pages(&[&["Alder Supplies", "Total: CLF (1.234,5678)"]]), "GBP").await;
	assert_eq!(jpy.total_minor, Some(12345));
	assert_eq!(jpy.tax_minor, None);
	assert_eq!(kwd.total_minor, Some(125));
	assert_eq!(kwd.tax_minor, None);
	assert_eq!(clf.total_minor, Some(-12_345_678));
}

#[tokio::test]
async fn refuses_to_wrap_overflow_or_normalize_impossible_dates() {
	let receipt = read_pdf(
		text_pages(&[&["Alder Supplies", "Date: 2026-02-29", "Total: EUR 92233720368547758.08"]]),
		"GBP",
	)
	.await;
	assert_eq!(receipt.date, None);
	assert_eq!(receipt.total_minor, None);
}

#[tokio::test]
async fn rejects_mismatched_mime_types_and_malformed_pdfs() {
	let bytes = text_pages(&[&["Alder Supplies"]]);
	assert!(read(bytes.clone(), "image/jpeg", "GBP").await.unwrap_err().contains("malformed"));
	assert!(
		read(b"%PDF-1.4\nNot a document\n".to_vec(), "application/pdf", "GBP")
			.await
			.unwrap_err()
			.contains("valid, clearer copy")
	);
	assert!(read(bytes, "image/gif", "GBP").await.unwrap_err().contains("PNG, JPEG or PDF"));
}

#[tokio::test]
async fn reports_blank_pages_as_unreadable() {
	// The earlier test read a blank picture with OCR and found no text; a
	// picture fails closed here, and a PDF page with no text does the same.
	assert_eq!(read(png(&picture()), "image/png", "GBP").await.unwrap_err(), UNAVAILABLE);
	assert_eq!(read(text_pages(&[&[]]), "application/pdf", "GBP").await.unwrap_err(), UNAVAILABLE);
	// Text that holds no letter or digit is no receipt text.
	assert_eq!(
		read(text_pages(&[&["Alder"], &["-- ** --"]]), "application/pdf", "GBP").await.unwrap_err(),
		UNAVAILABLE
	);
}

#[tokio::test]
async fn rejects_oversized_text_output() {
	let long = "X".repeat(690);
	let lines: Vec<String> = (0..400).map(|i| format!("{i} {long}")).collect();
	let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
	let bytes = pages_pdf(&[&lines], &[], 12000, 11000);
	assert!(read(bytes, "application/pdf", "GBP").await.unwrap_err().contains("output limit"));
}

#[tokio::test]
async fn checks_byte_page_and_pixel_limits() {
	assert!(
		read(vec![0; 12 * 1024 * 1024 + 1], "application/pdf", "GBP")
			.await
			.unwrap_err()
			.contains("12 MiB")
	);
	let six: Vec<&[&str]> = vec![&["Receipt"]; 6];
	assert!(read(text_pages(&six), "application/pdf", "GBP").await.unwrap_err().contains("at most 5 pages"));
	// A header can claim more pixels than the decoder is allowed to unpack.
	assert!(read(png_header(7200, 7200), "image/png", "GBP").await.unwrap_err().contains("50 megapixels"));
}

/// Not in the earlier suite: exact minor units, and ambiguity left empty.
#[test]
fn parses_printed_amounts_exactly_or_not_at_all() {
	use super::extract::parse_minor;
	assert_eq!(parse_minor("24.00", 2), Some(2400));
	assert_eq!(parse_minor("1,234.56", 2), Some(123_456));
	assert_eq!(parse_minor("1.234,56", 2), Some(123_456));
	assert_eq!(parse_minor("12,345", 0), Some(12345));
	assert_eq!(parse_minor("0.125", 3), Some(125));
	// More places than the currency has are left empty, and a lone
	// separator reads only the way the currency allows.
	assert_eq!(parse_minor("1.50", 0), None);
	assert_eq!(parse_minor("1.234", 2), Some(123_400));
	assert_eq!(parse_minor("1.234", 3), None);
	assert_eq!(parse_minor("92233720368547758.08", 2), None);
}
