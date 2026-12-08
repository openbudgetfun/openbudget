//! Multi-page document scans: the pages a person captured, in their order,
//! written out as one PDF.
//!
//! A page is a JPEG photo, from the phone's document camera or from the
//! browser's camera. The PDF embeds each photo unchanged (`DCTDecode`), so
//! nothing is re-encoded and the file is built the same way on every
//! platform. The limits match what the server keeps and what the reader can
//! read: [`MAX_PAGES`] pages, [`MAX_PAGE_BYTES`] per photo and
//! [`MAX_PDF_BYTES`] for the whole file.

mod jpeg;
mod pdf;

use std::sync::Arc;

pub use jpeg::Jpeg;

/// The most pages one scan keeps, as the server allows.
pub const MAX_PAGES: usize = 40;
/// The largest photo one page may carry, as the reader accepts.
pub const MAX_PAGE_BYTES: usize = 4 * 1024 * 1024;
/// The largest PDF the server keeps.
pub const MAX_PDF_BYTES: usize = 12 * 1024 * 1024;
/// What the PDF adds per page besides its photo, with room to spare.
const PAGE_OVERHEAD_BYTES: usize = 1024;
/// The catalogue, page tree, information, cross-reference table and trailer.
const DOCUMENT_OVERHEAD_BYTES: usize = 2048;

/// Why a page or a scan was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanError {
	/// The page is not a complete baseline or progressive JPEG.
	NotJpeg,
	/// The JPEG is neither greyscale nor colour (for example CMYK).
	UnsupportedColour,
	/// One page's photo is larger than [`MAX_PAGE_BYTES`].
	PageTooLarge,
	/// The scan already has [`MAX_PAGES`] pages.
	TooManyPages,
	/// The PDF would be larger than [`MAX_PDF_BYTES`], or than the scan's
	/// own lower limit.
	TooLarge,
	/// There are no pages to write.
	Empty,
}

/// One captured page: a JPEG photo and the quarter turns the person added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
	jpeg: Jpeg,
	bytes: Arc<Vec<u8>>,
	/// Clockwise quarter turns added after capture, 0 to 3.
	turns: u8,
}

impl Page {
	/// Checks a captured photo and keeps it as a page.
	pub fn new(bytes: Vec<u8>) -> Result<Self, ScanError> {
		Self::shared(Arc::new(bytes))
	}

	/// Like [`Page::new`] for bytes the caller also keeps, such as a preview.
	pub fn shared(bytes: Arc<Vec<u8>>) -> Result<Self, ScanError> {
		if bytes.len() > MAX_PAGE_BYTES {
			return Err(ScanError::PageTooLarge);
		}
		let jpeg = Jpeg::read(&bytes)?;
		Ok(Self {
			jpeg,
			bytes,
			turns: 0,
		})
	}

	/// The photo's bytes, unchanged.
	pub fn bytes(&self) -> &Arc<Vec<u8>> {
		&self.bytes
	}

	/// The photo's header: its size, colour and orientation.
	pub fn jpeg(&self) -> &Jpeg {
		&self.jpeg
	}

	/// How far the page is turned clockwise from the photo's stored pixels,
	/// in degrees: the camera's own orientation plus the person's turns.
	pub fn rotation(&self) -> u16 {
		(self.jpeg.orientation_degrees() + 90 * u16::from(self.turns)) % 360
	}

	/// The page turned a further quarter clockwise.
	pub fn turned(&self) -> Self {
		Self {
			turns: (self.turns + 1) % 4,
			..self.clone()
		}
	}

	/// Width over height as the page is shown, after every turn.
	pub fn aspect(&self) -> f64 {
		let (width, height) = (f64::from(self.jpeg.width), f64::from(self.jpeg.height));
		if self.rotation() % 180 == 0 {
			width / height
		} else {
			height / width
		}
	}

	fn cost(&self) -> usize {
		self.bytes.len() + PAGE_OVERHEAD_BYTES
	}
}

/// The pages of one scan, in reading order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scan {
	pages: Vec<Page>,
	max_bytes: usize,
}

impl Default for Scan {
	fn default() -> Self {
		Self {
			pages: Vec::new(),
			max_bytes: MAX_PDF_BYTES,
		}
	}
}

impl Scan {
	pub fn new() -> Self {
		Self::default()
	}

	/// A scan whose PDF stays under `max_bytes`, for a host that cannot send
	/// a full [`MAX_PDF_BYTES`] in one request. Never above that limit.
	pub fn limited(max_bytes: usize) -> Self {
		Self {
			pages: Vec::new(),
			max_bytes: max_bytes.min(MAX_PDF_BYTES),
		}
	}

	/// The largest PDF this scan writes.
	pub fn max_bytes(&self) -> usize {
		self.max_bytes
	}

	pub fn pages(&self) -> &[Page] {
		&self.pages
	}

	pub fn len(&self) -> usize {
		self.pages.len()
	}

	pub fn is_empty(&self) -> bool {
		self.pages.is_empty()
	}

	/// The PDF's size before it is written, within a few hundred bytes.
	pub fn estimated_bytes(&self) -> usize {
		DOCUMENT_OVERHEAD_BYTES + self.pages.iter().map(Page::cost).sum::<usize>()
	}

	/// Adds `page` after the last one.
	pub fn push(&mut self, page: Page) -> Result<(), ScanError> {
		if self.pages.len() >= MAX_PAGES {
			return Err(ScanError::TooManyPages);
		}
		if self.estimated_bytes() + page.cost() > self.max_bytes {
			return Err(ScanError::TooLarge);
		}
		self.pages.push(page);
		Ok(())
	}

	/// Puts `page` in place of the page at `index`, as a retake does.
	pub fn replace(&mut self, index: usize, page: Page) -> Result<(), ScanError> {
		let Some(old) = self.pages.get(index) else {
			return self.push(page);
		};
		if self.estimated_bytes() - old.cost() + page.cost() > self.max_bytes {
			return Err(ScanError::TooLarge);
		}
		self.pages[index] = page;
		Ok(())
	}

	/// Removes and returns the page at `index`.
	pub fn remove(&mut self, index: usize) -> Option<Page> {
		(index < self.pages.len()).then(|| self.pages.remove(index))
	}

	/// Moves the page at `from` so it becomes page `to`. Out-of-range
	/// positions change nothing.
	pub fn move_page(&mut self, from: usize, to: usize) -> bool {
		if from >= self.pages.len() || to >= self.pages.len() || from == to {
			return false;
		}
		let page = self.pages.remove(from);
		self.pages.insert(to, page);
		true
	}

	/// Turns the page at `index` a quarter clockwise.
	pub fn turn(&mut self, index: usize) -> bool {
		let Some(page) = self.pages.get_mut(index) else {
			return false;
		};
		*page = page.turned();
		true
	}

	/// Writes every page, in order, into one PDF.
	///
	/// `title` names the document in a viewer's title bar; it is not drawn
	/// on any page.
	pub fn pdf(&self, title: Option<&str>) -> Result<Vec<u8>, ScanError> {
		if self.pages.is_empty() {
			return Err(ScanError::Empty);
		}
		let bytes = pdf::write(&self.pages, title);
		if bytes.len() > self.max_bytes {
			return Err(ScanError::TooLarge);
		}
		Ok(bytes)
	}
}

#[cfg(test)]
pub(crate) mod tests;
