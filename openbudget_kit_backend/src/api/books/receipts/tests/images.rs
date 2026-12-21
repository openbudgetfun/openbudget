//! `receipt_image_test.dart`. The compact copy is a JPEG here: the image
//! encoder available to this server writes only lossless WebP.

use super::media::DURABLE_PIXELS;
use super::media::DURABLE_SIDE;
use super::media::image_for_reader;
use super::media::image_size;
use super::media::is_receipt_media;
use super::media::optimize;
use super::media::optimize_with;
use super::*;

/// A cream photo with optional noise and a printed band, as `_photo` drew.
fn photo(width: u32, height: u32, amplitude: u32) -> RgbImage {
	let mut noise = Noise::new();
	let mut image = RgbImage::from_fn(width, height, |_, _| {
		if amplitude == 0 {
			return Rgb([252, 250, 244]);
		}
		let state = noise.next();
		let delta = ((state >> 24) & (amplitude * 2 + 1)) as i32 - amplitude as i32;
		let channel = |base: i32| (base + delta).clamp(0, 255) as u8;
		Rgb([channel(252), channel(250), channel(244)])
	});
	for y in 80..128 {
		for x in 80..400.min(width) {
			image.put_pixel(x, y, Rgb([0, 0, 0]));
		}
	}
	image
}

fn decode_jpeg(bytes: &[u8]) -> image::DynamicImage {
	image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg).unwrap()
}

/// A JPEG with an EXIF orientation of 6: the camera was turned a quarter.
fn rotated_jpeg(image: &RgbImage) -> Vec<u8> {
	let exif = [
		b'M', b'M', 0, 42, 0, 0, 0, 8, // big-endian TIFF header, IFD at 8
		0, 1, // one entry
		0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, // Orientation = 6
		0, 0, 0, 0, // no next IFD
	];
	let mut out = Vec::new();
	let mut encoder = JpegEncoder::new_with_quality(&mut out, 92);
	encoder.set_exif_metadata(exif.to_vec()).unwrap();
	encoder
		.write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgb8)
		.unwrap();
	out
}

#[test]
fn recognises_durable_webp_framing() {
	let mut webp = Vec::new();
	image::DynamicImage::ImageRgb8(photo(1200, 800, 0))
		.write_to(&mut Cursor::new(&mut webp), image::ImageFormat::WebP)
		.unwrap();
	assert!(is_receipt_media(&webp, "image/webp"));
	assert!(!is_receipt_media(&webp[..20], "image/webp"));
}

#[test]
fn keeps_a_small_photo_exactly() {
	let bytes = jpeg(&photo(1200, 800, 0), 75);
	assert_eq!(optimize(&bytes, "image/jpeg").unwrap().map(|c| c.bytes), None);
}

#[test]
fn shrinks_a_12_megapixel_photo_to_a_durable_jpeg() {
	let bytes = jpeg(&photo(3024, 4032, 16), 92);
	assert!(bytes.len() > 2 * 1024 * 1024, "{}", bytes.len());
	let optimized = optimize(&bytes, "image/jpeg").unwrap().unwrap();
	assert!(optimized.bytes.len() < bytes.len());
	assert!(optimized.width <= DURABLE_SIDE);
	assert!(optimized.height <= DURABLE_SIDE);
	assert!(u64::from(optimized.width) * u64::from(optimized.height) <= DURABLE_PIXELS);
	assert_eq!(image_size(&optimized.bytes, "image/jpeg"), Some((optimized.width, optimized.height)));
	let decoded = decode_jpeg(&optimized.bytes);
	assert_eq!((decoded.width(), decoded.height()), (optimized.width, optimized.height));
}

#[test]
fn can_still_write_a_jpeg_at_another_quality_for_comparison() {
	let bytes = jpeg(&photo(3024, 4032, 16), 92);
	let optimized = optimize_with(&bytes, "image/jpeg", DURABLE_SIDE, 82).unwrap().unwrap();
	decode_jpeg(&optimized.bytes);
}

#[test]
fn bakes_the_exif_orientation_into_the_pixels() {
	let optimized = optimize(&rotated_jpeg(&photo(4000, 3000, 4)), "image/jpeg").unwrap().unwrap();
	assert!(optimized.height > optimized.width);
	assert_eq!(optimized.height, DURABLE_SIDE);
	decode_jpeg(&optimized.bytes);
}

#[test]
fn flattens_a_transparent_png_onto_white_before_saving() {
	let mut image = image::RgbaImage::from_pixel(3000, 1800, image::Rgba([0, 0, 0, 0]));
	for y in 200..248 {
		for x in 100..400 {
			image.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
		}
	}
	// An opaque photo in the lower half keeps the PNG larger than its JPEG,
	// so the compact copy is kept; the corner stays transparent.
	let mut noise = Noise::new();
	for y in 900..1800 {
		for x in 0..3000 {
			let state = noise.next();
			image.put_pixel(x, y, image::Rgba([(state >> 24) as u8, (state >> 16) as u8, (state >> 8) as u8, 255]));
		}
	}
	let mut bytes = Vec::new();
	PngEncoder::new(Cursor::new(&mut bytes))
		.write_image(image.as_raw(), 3000, 1800, image::ExtendedColorType::Rgba8)
		.unwrap();
	let optimized = optimize(&bytes, "image/png").unwrap().unwrap();
	let decoded = decode_jpeg(&optimized.bytes).into_rgb8();
	let corner = decoded.get_pixel(0, 0);
	assert!(corner.0.iter().all(|&c| c > 245), "{corner:?}");
}

#[test]
fn rejects_malformed_and_oversized_images() {
	assert!(optimize(&[1, 2, 3], "image/jpeg").is_err());
	let mut header = vec![137, 80, 78, 71, 13, 10, 26, 10];
	header.extend_from_slice(&13u32.to_be_bytes());
	header.extend_from_slice(&0x4948_4452u32.to_be_bytes());
	header.extend_from_slice(&8000u32.to_be_bytes());
	header.extend_from_slice(&7000u32.to_be_bytes());
	header.extend_from_slice(&[8, 0, 0, 0, 0, 0, 0, 0, 0]);
	assert!(optimize(&header, "image/png").is_err());
	// The earlier reader path refused a malformed WebP, and so does this one.
	assert!(image_for_reader(&[1, 2, 3], "image/webp").is_err());
	assert!(!is_receipt_media(&[1, 2, 3], "image/webp"));
	assert!(media::bounded_size(&[1, 2, 3], "image/webp").is_err());
}

#[test]
fn decodes_a_durable_webp_to_a_transient_png_for_ocr() {
	let optimized = optimize(&jpeg(&photo(3024, 4032, 16), 92), "image/jpeg").unwrap().unwrap();
	// The durable copy the earlier server kept was a WebP of this size.
	let mut webp = Vec::new();
	decode_jpeg(&optimized.bytes)
		.write_to(&mut Cursor::new(&mut webp), image::ImageFormat::WebP)
		.unwrap();
	let png = image_for_reader(&webp, "image/webp").unwrap();
	assert_eq!(image_size(&png, "image/png"), Some((optimized.width, optimized.height)));
	let decoded = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
	assert_eq!((decoded.width(), decoded.height()), (optimized.width, optimized.height));
}

#[test]
fn returns_jpeg_and_png_bytes_unchanged_to_a_reader() {
	let bytes = png(&photo(1200, 800, 0));
	assert_eq!(image_for_reader(&bytes, "image/png").unwrap(), bytes);
	let bytes = jpeg(&photo(1200, 800, 0), 75);
	assert_eq!(image_for_reader(&bytes, "image/jpeg").unwrap(), bytes);
}

/// Not in the earlier suite: a WebP larger than the durable size is read
/// at that size, so OCR never sees a full camera frame.
#[test]
fn shrinks_a_large_webp_for_the_reader() {
	let mut webp = Vec::new();
	image::DynamicImage::ImageRgb8(photo(3000, 1000, 0))
		.write_to(&mut Cursor::new(&mut webp), image::ImageFormat::WebP)
		.unwrap();
	let png = image_for_reader(&webp, "image/webp").unwrap();
	assert_eq!(image_size(&png, "image/png"), Some((DURABLE_SIDE, 800)));
}
