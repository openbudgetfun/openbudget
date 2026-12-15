//! Scanning documents page by page and keeping them as one PDF.
//!
//! [`ScanSheet`] holds the pages of a scan in progress, each with its web
//! preview, and checks every change against [`openbudget_scan`]'s limits.
//! The Documents screen (`more/receipts.rs`) draws it, saves it through the
//! budget's private document store and offers what to attach it to.

pub(crate) mod capture;

use std::sync::Arc;

use openbudget_scan::Page;
use openbudget_scan::Scan;
use openbudget_scan::ScanError;

use self::capture::Preview;
use self::capture::not_a_photo;
use openbudget_messages::En;
use openbudget_messages::Messages;

/// The largest PDF this build sends in one request. A native app's request
/// crosses the host bridge, whose payload limit is 8 MB.
pub(crate) const fn max_pdf_bytes() -> usize {
	if cfg!(feature = "native") {
		7 * 1024 * 1024
	} else {
		openbudget_scan::MAX_PDF_BYTES
	}
}

/// One captured page and, on the web, the address its photo shows at.
#[derive(Clone)]
pub(crate) struct Shot {
	pub(crate) page: Page,
	pub(crate) preview: Option<Arc<Preview>>,
}

impl Shot {
	fn new(page: Page) -> Self {
		let preview = Preview::new(page.bytes()).map(Arc::new);
		Self { page, preview }
	}

	/// The address of the photo, on the web.
	pub(crate) fn preview(&self) -> Option<&str> {
		self.preview.as_deref().map(|preview| preview.0.as_str())
	}
}

/// What the scan is doing now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
	Ready,
	/// Waiting for the camera or the photo chooser. `retake` names the page
	/// a single new photo replaces.
	Capturing {
		retake: Option<usize>,
	},
	Saving,
}

/// A scan in progress: its pages in order, the name the person typed, and
/// the last thing that went wrong.
#[derive(Clone)]
pub(crate) struct ScanSheet {
	pub(crate) shots: Vec<Shot>,
	pub(crate) title: String,
	pub(crate) step: Step,
	pub(crate) problem: Option<&'static str>,
}

impl Default for ScanSheet {
	fn default() -> Self {
		Self {
			shots: Vec::new(),
			title: String::new(),
			step: Step::Ready,
			problem: None,
		}
	}
}

impl ScanSheet {
	/// The pages as a scan, with this build's size limit.
	pub(crate) fn scan(&self) -> Scan {
		let mut scan = Scan::limited(max_pdf_bytes());
		for shot in &self.shots {
			// Every page was checked against the same limits when added.
			let _ = scan.push(shot.page.clone());
		}
		scan
	}

	/// Adds captured photos after the last page, or puts the first in place
	/// of page `retake`. Stops at the first photo that does not fit and says
	/// why; the pages before it stay.
	pub(crate) fn add(&mut self, photos: Vec<Vec<u8>>, retake: Option<usize>) {
		self.problem = None;
		let mut scan = self.scan();
		for (index, bytes) in photos.into_iter().enumerate() {
			let page = match Page::new(bytes) {
				Ok(page) => page,
				Err(error) => {
					self.problem = Some(message(error));
					return;
				}
			};
			let placed = match retake.filter(|_| index == 0) {
				Some(at) if at < self.shots.len() => scan.replace(at, page.clone()),
				_ => scan.push(page.clone()),
			};
			if let Err(error) = placed {
				self.problem = Some(message(error));
				return;
			}
			match retake.filter(|_| index == 0) {
				Some(at) if at < self.shots.len() => self.shots[at] = Shot::new(page),
				_ => self.shots.push(Shot::new(page)),
			}
		}
	}

	pub(crate) fn turn(&mut self, index: usize) {
		if let Some(shot) = self.shots.get_mut(index) {
			shot.page = shot.page.turned();
		}
	}

	/// Moves page `from` to position `to`.
	pub(crate) fn move_page(&mut self, from: usize, to: usize) {
		if from < self.shots.len() && to < self.shots.len() && from != to {
			let shot = self.shots.remove(from);
			self.shots.insert(to, shot);
		}
	}

	pub(crate) fn remove(&mut self, index: usize) {
		if index < self.shots.len() {
			self.shots.remove(index);
			self.problem = None;
		}
	}

	/// The name to keep, or none to show the file name.
	pub(crate) fn kept_title(&self) -> Option<String> {
		let title: String = self
			.title
			.trim()
			.chars()
			.filter(|ch| !ch.is_control())
			.take(150)
			.collect();
		(!title.is_empty()).then_some(title)
	}

	/// The PDF's file name: the title, or "Scan" and `date`.
	pub(crate) fn file_name(&self, date: &str) -> String {
		let stem: String = self
			.kept_title()
			.unwrap_or_else(|| format!("Scan {date}"))
			.chars()
			.filter(|ch| !matches!(ch, '/' | '\\'))
			.take(140)
			.collect();
		format!("{}.pdf", stem.trim())
	}
}

/// What to tell the person when a page or scan is refused.
pub(crate) fn message(error: ScanError) -> &'static str {
	match error {
		ScanError::TooManyPages => En.documents_too_many_pages(),
		ScanError::TooLarge | ScanError::PageTooLarge => En.documents_too_large(),
		ScanError::NotJpeg | ScanError::UnsupportedColour | ScanError::Empty => not_a_photo(),
	}
}

#[cfg(test)]
pub(crate) mod tests {
	use super::*;

	/// A real JPEG of `width` by `height`: a white page with one dark line.
	pub(crate) fn photo(width: u16, height: u16) -> Vec<u8> {
		// A baseline greyscale JPEG header is enough for the page checks;
		// the reader is never called in these tests.
		let mut jpeg = vec![0xff, 0xd8];
		jpeg.extend_from_slice(&[0xff, 0xc0, 0, 11, 8]);
		jpeg.extend_from_slice(&height.to_be_bytes());
		jpeg.extend_from_slice(&width.to_be_bytes());
		jpeg.extend_from_slice(&[1, 1, 0x11, 0]);
		jpeg.extend_from_slice(&[0xff, 0xd9]);
		jpeg
	}

	#[test]
	fn pages_are_added_retaken_moved_turned_and_removed_in_order() {
		let mut sheet = ScanSheet::default();
		sheet.add(vec![photo(30, 40), photo(40, 30)], None);
		sheet.add(vec![photo(50, 50)], None);
		assert_eq!(sheet.shots.len(), 3);
		sheet.add(vec![photo(60, 80)], Some(1));
		let sizes = |sheet: &ScanSheet| -> Vec<(u32, u32)> {
			sheet
				.shots
				.iter()
				.map(|shot| (shot.page.jpeg().width, shot.page.jpeg().height))
				.collect()
		};
		assert_eq!(sizes(&sheet), [(30, 40), (60, 80), (50, 50)]);
		sheet.move_page(2, 0);
		assert_eq!(sizes(&sheet), [(50, 50), (30, 40), (60, 80)]);
		sheet.turn(1);
		assert_eq!(sheet.shots[1].page.rotation(), 90);
		sheet.remove(0);
		assert_eq!(sizes(&sheet), [(30, 40), (60, 80)]);
		assert_eq!(sheet.scan().len(), 2);
		assert!(sheet.scan().pdf(None).unwrap().starts_with(b"%PDF-"));
	}

	#[test]
	fn a_photo_that_is_not_a_page_or_does_not_fit_says_why() {
		let mut sheet = ScanSheet::default();
		sheet.add(
			vec![photo(10, 10), b"not a photo".to_vec(), photo(10, 10)],
			None,
		);
		assert_eq!(sheet.shots.len(), 1);
		assert_eq!(sheet.problem, Some(not_a_photo()));

		let mut sheet = ScanSheet::default();
		sheet.add(vec![photo(8, 8); openbudget_scan::MAX_PAGES + 1], None);
		assert_eq!(sheet.shots.len(), openbudget_scan::MAX_PAGES);
		assert_eq!(sheet.problem, Some(En.documents_too_many_pages()));
		sheet.remove(0);
		assert_eq!(sheet.problem, None);
	}

	#[test]
	fn the_title_names_the_file_or_the_date_does() {
		let mut sheet = ScanSheet::default();
		assert_eq!(sheet.kept_title(), None);
		assert_eq!(sheet.file_name("2026-12-06"), "Scan 2026-12-06.pdf");
		sheet.title = "  Car / insurance\u{7}  ".into();
		assert_eq!(sheet.kept_title().as_deref(), Some("Car / insurance"));
		assert_eq!(sheet.file_name("2026-12-06"), "Car  insurance.pdf");
	}
}
