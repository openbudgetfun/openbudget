//! A small PDF 1.4 writer: one photo per page, one cross-reference table.
//!
//! The output is a single revision with a classic `xref` table and no
//! compression, encryption or incremental update, which is what the
//! OpenBudget reader and the server's file check both accept.

use std::fmt::Write as _;

use crate::Page;

/// The long side of every page, in points: the long side of A4.
const LONG_SIDE: f64 = 842.0;

/// Writes `pages` into one PDF. The caller checks the size limits.
pub(crate) fn write(pages: &[Page], title: Option<&str>) -> Vec<u8> {
	let mut out = Writer::default();
	out.bytes
		.extend_from_slice(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n");

	// 1: catalogue, 2: page tree, 3: information, then three objects a page.
	let page_id = |index: usize| 4 + index * 3;
	out.object(1, |body| body.push_str("<< /Type /Catalog /Pages 2 0 R >>"));
	out.object(2, |body| {
		body.push_str("<< /Type /Pages /Kids [");
		for index in 0..pages.len() {
			let _ = write!(body, "{} 0 R ", page_id(index));
		}
		let _ = write!(body, "] /Count {} >>", pages.len());
	});
	out.object(3, |body| {
		body.push_str("<< /Producer (OpenBudget)");
		if let Some(title) = title.map(str::trim).filter(|title| !title.is_empty()) {
			body.push_str(" /Title ");
			body.push_str(&text_string(title));
		}
		body.push_str(" >>");
	});

	for (index, page) in pages.iter().enumerate() {
		let id = page_id(index);
		let jpeg = page.jpeg();
		// The page box has the photo's stored shape; /Rotate shows it turned.
		let scale = LONG_SIDE / f64::from(jpeg.width.max(jpeg.height));
		let width = number(f64::from(jpeg.width) * scale);
		let height = number(f64::from(jpeg.height) * scale);
		out.object(id, |body| {
			let _ = write!(
				body,
				"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Rotate {} \
				 /Resources << /XObject << /Page {} 0 R >> >> /Contents {} 0 R >>",
				page.rotation(),
				id + 2,
				id + 1,
			);
		});
		let drawing = format!("q {width} 0 0 {height} 0 0 cm /Page Do Q");
		out.stream(id + 1, "", drawing.as_bytes());
		let colour = if jpeg.components == 1 {
			"/DeviceGray"
		} else {
			"/DeviceRGB"
		};
		out.stream(
			id + 2,
			&format!(
				"/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {colour} \
				 /BitsPerComponent 8 /Filter /DCTDecode ",
				jpeg.width, jpeg.height,
			),
			page.bytes(),
		);
	}
	out.finish()
}

#[derive(Default)]
struct Writer {
	bytes: Vec<u8>,
	/// Each object's byte offset, by object number less one.
	offsets: Vec<usize>,
}

impl Writer {
	fn start(&mut self, id: usize) {
		debug_assert_eq!(id, self.offsets.len() + 1, "objects are written in order");
		self.offsets.push(self.bytes.len());
		self.bytes
			.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
	}

	fn object(&mut self, id: usize, body: impl FnOnce(&mut String)) {
		self.start(id);
		let mut text = String::new();
		body(&mut text);
		self.bytes.extend_from_slice(text.as_bytes());
		self.bytes.extend_from_slice(b"\nendobj\n");
	}

	fn stream(&mut self, id: usize, dictionary: &str, data: &[u8]) {
		self.start(id);
		self.bytes.extend_from_slice(
			format!("<< {dictionary}/Length {} >>\nstream\n", data.len()).as_bytes(),
		);
		self.bytes.extend_from_slice(data);
		self.bytes.extend_from_slice(b"\nendstream\nendobj\n");
	}

	fn finish(mut self) -> Vec<u8> {
		let table = self.bytes.len();
		let size = self.offsets.len() + 1;
		let mut xref = format!("xref\n0 {size}\n0000000000 65535 f \n");
		for offset in &self.offsets {
			let _ = writeln!(xref, "{offset:010} 00000 n ");
		}
		let _ = write!(
			xref,
			"trailer\n<< /Size {size} /Root 1 0 R /Info 3 0 R >>\nstartxref\n{table}\n%%EOF\n"
		);
		self.bytes.extend_from_slice(xref.as_bytes());
		self.bytes
	}
}

/// A point value with at most two decimals and no trailing zeros.
fn number(value: f64) -> String {
	let text = format!("{value:.2}");
	text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Any text as a PDF text string: UTF-16BE with a byte-order mark, in hex,
/// so no character needs escaping.
fn text_string(text: &str) -> String {
	let mut hex = String::from("<FEFF");
	for unit in text.chars().take(150).collect::<String>().encode_utf16() {
		let _ = write!(hex, "{unit:04X}");
	}
	hex.push('>');
	hex
}
