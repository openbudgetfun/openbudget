use std::io::Cursor;

use image::ImageFormat;
use image::Rgb;
use image::RgbImage;
use lopdf::Document;
use lopdf::Object;

use super::*;

/// A real colour JPEG of `width` by `height` with a dark band to read.
pub(crate) fn photo(width: u32, height: u32) -> Vec<u8> {
	let image = RgbImage::from_fn(width, height, |x, y| {
		if y > height / 3 && y < height / 2 && x > width / 8 {
			Rgb([20, 20, 20])
		} else {
			Rgb([250, 248, 240])
		}
	});
	let mut bytes = Cursor::new(Vec::new());
	image.write_to(&mut bytes, ImageFormat::Jpeg).unwrap();
	bytes.into_inner()
}

/// `jpeg` with an APP1 Exif segment that records `orientation`.
fn with_orientation(jpeg: &[u8], orientation: u8, big_endian: bool) -> Vec<u8> {
	let mut tiff: Vec<u8> = if big_endian {
		b"MM\0\x2a\0\0\0\x08".to_vec()
	} else {
		b"II\x2a\0\x08\0\0\0".to_vec()
	};
	let short = |value: u16| {
		if big_endian {
			value.to_be_bytes()
		} else {
			value.to_le_bytes()
		}
	};
	let long = |value: u32| {
		if big_endian {
			value.to_be_bytes()
		} else {
			value.to_le_bytes()
		}
	};
	tiff.extend_from_slice(&short(2));
	// An unrelated tag first, then the orientation.
	tiff.extend_from_slice(&short(0x010f));
	tiff.extend_from_slice(&short(2));
	tiff.extend_from_slice(&long(4));
	tiff.extend_from_slice(b"Cam\0");
	tiff.extend_from_slice(&short(0x0112));
	tiff.extend_from_slice(&short(3));
	tiff.extend_from_slice(&long(1));
	tiff.extend_from_slice(&short(u16::from(orientation)));
	tiff.extend_from_slice(&[0, 0]);
	tiff.extend_from_slice(&long(0));
	let mut segment = b"Exif\0\0".to_vec();
	segment.extend_from_slice(&tiff);
	let mut out = jpeg[..2].to_vec();
	out.extend_from_slice(&[0xff, 0xe1]);
	out.extend_from_slice(&((segment.len() + 2) as u16).to_be_bytes());
	out.extend_from_slice(&segment);
	out.extend_from_slice(&jpeg[2..]);
	out
}

#[test]
fn reads_the_frame_and_every_orientation() {
	let jpeg = photo(64, 48);
	assert_eq!(
		Jpeg::read(&jpeg).unwrap(),
		Jpeg {
			width: 64,
			height: 48,
			components: 3,
			orientation: 1,
		}
	);
	for (orientation, degrees) in [(1, 0), (3, 180), (6, 90), (8, 270), (5, 90), (2, 0)] {
		for big in [true, false] {
			let read = Jpeg::read(&with_orientation(&jpeg, orientation, big)).unwrap();
			assert_eq!(read.orientation, orientation);
			assert_eq!(read.orientation_degrees(), degrees);
			assert_eq!((read.width, read.height), (64, 48));
		}
	}
	// An orientation out of range is ignored.
	assert_eq!(
		Jpeg::read(&with_orientation(&jpeg, 9, false))
			.unwrap()
			.orientation,
		1
	);
}

#[test]
fn refuses_what_is_not_a_whole_colour_or_grey_jpeg() {
	let jpeg = photo(16, 16);
	assert_eq!(Jpeg::read(b""), Err(ScanError::NotJpeg));
	assert_eq!(Jpeg::read(b"\x89PNG\r\n\x1a\n"), Err(ScanError::NotJpeg));
	assert_eq!(Jpeg::read(&jpeg[..jpeg.len() - 2]), Err(ScanError::NotJpeg));
	assert_eq!(
		Jpeg::read(&[0xff, 0xd8, 0xff, 0xd9]),
		Err(ScanError::NotJpeg)
	);
	// A segment length that runs past the end.
	assert_eq!(
		Jpeg::read(&[0xff, 0xd8, 0xff, 0xe0, 0x40, 0, 0xff, 0xd9]),
		Err(ScanError::NotJpeg)
	);
	// A four-channel (CMYK) frame.
	let cmyk = [
		0xff, 0xd8, 0xff, 0xc0, 0, 11, 8, 0, 2, 0, 2, 4, 0, 0, 0, 0xff, 0xd9,
	];
	assert_eq!(Jpeg::read(&cmyk), Err(ScanError::UnsupportedColour));
	// A lossless frame.
	let lossless = [
		0xff, 0xd8, 0xff, 0xc3, 0, 11, 8, 0, 2, 0, 2, 1, 0, 0, 0, 0xff, 0xd9,
	];
	assert_eq!(Jpeg::read(&lossless), Err(ScanError::NotJpeg));
	assert_eq!(
		Page::new(vec![0; MAX_PAGE_BYTES + 1]),
		Err(ScanError::PageTooLarge)
	);
}

#[test]
fn keeps_pages_in_the_order_the_person_sets() {
	let first = Page::new(photo(30, 40)).unwrap();
	let second = Page::new(photo(40, 30)).unwrap();
	let third = Page::new(photo(20, 20)).unwrap();
	let mut scan = Scan::new();
	assert_eq!(scan.pdf(None), Err(ScanError::Empty));
	for page in [&first, &second, &third] {
		scan.push(page.clone()).unwrap();
	}
	assert!(scan.move_page(2, 0));
	assert_eq!(scan.pages(), [third.clone(), first.clone(), second.clone()]);
	assert!(!scan.move_page(0, 3));
	assert!(!scan.move_page(1, 1));

	let retake = Page::new(photo(50, 60)).unwrap();
	scan.replace(1, retake.clone()).unwrap();
	assert_eq!(scan.remove(0), Some(third));
	assert_eq!(scan.remove(5), None);
	assert_eq!(scan.pages(), [retake, second]);

	assert!(scan.turn(1));
	assert!(!scan.turn(2));
	assert_eq!(scan.pages()[1].rotation(), 90);
	assert!((scan.pages()[1].aspect() - 0.75).abs() < 1e-9);
	for _ in 0..3 {
		scan.turn(1);
	}
	assert_eq!(scan.pages()[1].rotation(), 0);
}

#[test]
fn stops_at_the_page_and_size_limits() {
	let small = Page::new(photo(8, 8)).unwrap();
	let mut scan = Scan::new();
	for _ in 0..MAX_PAGES {
		scan.push(small.clone()).unwrap();
	}
	assert_eq!(scan.push(small.clone()), Err(ScanError::TooManyPages));

	// Three 3.9 MB photos fit under 12 MB; a fourth does not.
	let big = {
		let mut jpeg = photo(8, 8);
		let end = jpeg.split_off(jpeg.len() - 2);
		// Pad with a comment-free APP15 segment chain before the image data.
		let mut padded = jpeg[..2].to_vec();
		while padded.len() + jpeg.len() + 65_600 < 3_900_000 {
			padded.extend_from_slice(&[0xff, 0xef, 0xff, 0xff]);
			padded.extend_from_slice(&[0; 65_533]);
		}
		padded.extend_from_slice(&jpeg[2..]);
		padded.extend_from_slice(&end);
		Page::new(padded).unwrap()
	};
	let mut scan = Scan::new();
	for _ in 0..3 {
		scan.push(big.clone()).unwrap();
	}
	assert_eq!(scan.push(big.clone()), Err(ScanError::TooLarge));
	assert_eq!(scan.replace(0, big.clone()), Ok(()));
	assert!(scan.pdf(None).unwrap().len() <= MAX_PDF_BYTES);

	// A host with a smaller request limit stops sooner, and never later.
	let mut phone = Scan::limited(7 * 1024 * 1024);
	phone.push(big.clone()).unwrap();
	assert_eq!(phone.push(big.clone()), Err(ScanError::TooLarge));
	assert_eq!(Scan::limited(usize::MAX).max_bytes(), MAX_PDF_BYTES);
}

#[test]
fn writes_one_pdf_page_per_photo_with_the_photo_unchanged() {
	let portrait = photo(300, 400);
	let landscape = with_orientation(&photo(400, 300), 6, false);
	let mut scan = Scan::new();
	scan.push(Page::new(portrait.clone()).unwrap()).unwrap();
	scan.push(Page::new(landscape.clone()).unwrap()).unwrap();
	scan.turn(0);
	let bytes = scan.pdf(Some("  Car insurance — renewal 2027 ")).unwrap();

	assert!(bytes.starts_with(b"%PDF-1.4\n"));
	assert!(bytes.ends_with(b"%%EOF\n"));
	let document = Document::load_mem(&bytes).unwrap();
	let pages = document.get_pages();
	assert_eq!(pages.len(), 2);

	let info = document
		.trailer
		.get(b"Info")
		.unwrap()
		.as_reference()
		.unwrap();
	let title = document
		.get_dictionary(info)
		.unwrap()
		.get(b"Title")
		.unwrap()
		.as_str()
		.unwrap();
	assert_eq!(
		lopdf::decode_text_string(&Object::String(
			title.to_vec(),
			lopdf::StringFormat::Hexadecimal
		))
		.unwrap(),
		"Car insurance — renewal 2027"
	);

	for ((_, page_id), (jpeg, rotate, media)) in pages.into_iter().zip([
		(&portrait, 90, [0.0, 0.0, 631.5, 842.0]),
		(&landscape, 90, [0.0, 0.0, 842.0, 631.5]),
	]) {
		let page = document.get_dictionary(page_id).unwrap();
		assert_eq!(page.get(b"Rotate").unwrap().as_i64().unwrap(), rotate);
		let found: Vec<f32> = page
			.get(b"MediaBox")
			.unwrap()
			.as_array()
			.unwrap()
			.iter()
			.map(|value| value.as_float().unwrap())
			.collect();
		assert_eq!(found, media.map(|value| value as f32));
		let images = document.get_page_images(page_id).unwrap();
		assert_eq!(images.len(), 1);
		assert_eq!(images[0].content, jpeg.as_slice());
		assert_eq!(
			images[0].filters.as_deref(),
			Some(&["DCTDecode".to_owned()][..])
		);
		assert_eq!(images[0].color_space.as_deref(), Some("DeviceRGB"));
	}
}

#[test]
fn an_untitled_scan_has_no_title() {
	let mut scan = Scan::new();
	scan.push(Page::new(photo(10, 10)).unwrap()).unwrap();
	for title in [None, Some("   ")] {
		let document = Document::load_mem(&scan.pdf(title).unwrap()).unwrap();
		let info = document
			.trailer
			.get(b"Info")
			.unwrap()
			.as_reference()
			.unwrap();
		assert!(
			document
				.get_dictionary(info)
				.unwrap()
				.get(b"Title")
				.is_err()
		);
	}
}
