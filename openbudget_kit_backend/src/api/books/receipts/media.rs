//! What a kept receipt may be, checked from its bytes rather than from the
//! picker's claim, and the compact photo kept in place of a large one.
//!
//! The earlier server shrank large photos with libvips into a WebP. This
//! server has no lossy WebP encoder, so a large photo becomes a JPEG with the
//! same bounds (2400 px on the long edge, 6 MP, quality 80), the camera's
//! orientation applied to the pixels, transparency flattened onto white and
//! no metadata kept. Small photos and every PDF keep their exact bytes.

use std::io::Cursor;

use image::DynamicImage;
use image::ImageDecoder;
use image::ImageFormat;
use image::ImageReader;
use image::Limits;
use image::Rgb;
use image::RgbImage;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;

/// The largest receipt a client may stage. Phone cameras commonly produce
/// 5 to 8 MB originals.
pub(crate) const MAX_RECEIPT_BYTES: usize = 12 * 1024 * 1024;

/// The largest image decoded before shrinking. A safety bound, checked from
/// the header before any pixel is decoded.
pub(crate) const MAX_IMAGE_PIXELS: u64 = 50_000_000;
pub(crate) const MAX_IMAGE_SIDE: u32 = 12_000;

/// The kept photo: a long edge of 2400 px keeps dense receipt text readable
/// without keeping a 12 MP camera frame forever.
pub(crate) const DURABLE_SIDE: u32 = 2400;
pub(crate) const DURABLE_PIXELS: u64 = 6_000_000;
pub(crate) const DURABLE_QUALITY: u8 = 80;

/// A photo at or under this size, and within [`DURABLE_SIDE`], is kept as it
/// arrived.
const SHRINK_ABOVE_BYTES: usize = 2 * 1024 * 1024;
const MAX_OUTPUT_BYTES: usize = 6 * 1024 * 1024;
/// Enough for a 50 MP RGBA frame and its resized copy.
const MAX_DECODE_ALLOC: u64 = 384 * 1024 * 1024;

/// The media types a client may stage.
pub(crate) const STAGED_TYPES: [&str; 3] = ["image/jpeg", "image/png", "application/pdf"];

/// One compact image ready to be kept.
#[derive(Debug)]
pub(crate) struct Compact {
	pub bytes: Vec<u8>,
	#[cfg_attr(not(test), allow(dead_code, reason = "tests check the compact size"))]
	pub width: u32,
	#[cfg_attr(not(test), allow(dead_code, reason = "tests check the compact size"))]
	pub height: u32,
}

impl Compact {
	pub(crate) const MIME: &'static str = "image/jpeg";
	pub(crate) const EXTENSION: &'static str = "jpg";
}

/// The image could not be decoded or normalised. The message names no path
/// and repeats nothing from the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ImageProblem(pub &'static str);

const UNPREPARED: ImageProblem =
	ImageProblem("Could not prepare this receipt photo. Try a different JPEG or PNG.");

/// Checks the file framing independently of the picker claim and of any
/// reading: the right signature at the start and the right end marker.
pub(crate) fn is_receipt_media(bytes: &[u8], mime: &str) -> bool {
	let at = |offset: usize, signature: &[u8]| {
		bytes
			.get(offset..offset + signature.len())
			.is_some_and(|found| found == signature)
	};
	let tail = |signature: &[u8]| bytes.len() >= signature.len() && at(bytes.len() - signature.len(), signature);
	match mime {
		"image/jpeg" => bytes.len() > 10 && at(0, &[0xff, 0xd8, 0xff]) && tail(&[0xff, 0xd9]),
		"image/png" => {
			bytes.len() > 45
				&& at(0, &[137, 80, 78, 71, 13, 10, 26, 10])
				&& at(8, &[0, 0, 0, 13, 73, 72, 68, 82])
				&& tail(&[0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130])
		}
		"image/webp" => {
			bytes.len() > 30
				&& at(0, b"RIFF")
				&& at(8, b"WEBP")
				&& (at(12, b"VP8 ") || at(12, b"VP8L") || at(12, b"VP8X"))
		}
		"application/pdf" => {
			let start = bytes.len().saturating_sub(1024);
			bytes.len() > 16
				&& at(0, b"%PDF-")
				&& bytes[start..].trim_ascii_end().ends_with(b"%%EOF")
		}
		_ => false,
	}
}

/// Reads a PNG, JPEG or WebP header without decoding the image.
pub(crate) fn image_size(bytes: &[u8], mime: &str) -> Option<(u32, u32)> {
	match mime {
		"image/png" => png_size(bytes),
		"image/jpeg" => jpeg_size(bytes),
		"image/webp" => webp_size(bytes),
		_ => None,
	}
}

fn label(mime: &str) -> &'static str {
	match mime {
		"image/png" => "PNG",
		"image/jpeg" => "JPEG",
		"image/webp" => "WebP",
		_ => "image",
	}
}

/// The header's size, refused when malformed or beyond the decode bounds.
pub(crate) fn bounded_size(bytes: &[u8], mime: &str) -> Result<(u32, u32), ImageProblem> {
	let Some((width, height)) = image_size(bytes, mime).filter(|&(w, h)| w > 0 && h > 0) else {
		return Err(ImageProblem(match label(mime) {
			"PNG" => "The PNG receipt is malformed.",
			"WebP" => "The WebP receipt is malformed.",
			_ => "The JPEG receipt is malformed.",
		}));
	};
	if width > MAX_IMAGE_SIDE
		|| height > MAX_IMAGE_SIDE
		|| u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS
	{
		return Err(ImageProblem(
			"Receipt image exceeds 50 megapixels or 12,000 pixels on one side.",
		));
	}
	Ok((width, height))
}

/// Shrinks one photo when it is large enough to matter.
///
/// `None` means the uploaded bytes are small enough and are kept exactly as
/// they arrived: the path for small photos and every PDF. Only JPEG and PNG
/// uploads are considered; the header is checked before any decoding.
pub(crate) fn optimize(bytes: &[u8], mime: &str) -> Result<Option<Compact>, ImageProblem> {
	optimize_with(bytes, mime, DURABLE_SIDE, DURABLE_QUALITY)
}

pub(crate) fn optimize_with(
	bytes: &[u8],
	mime: &str,
	side: u32,
	quality: u8,
) -> Result<Option<Compact>, ImageProblem> {
	let format = match mime {
		"image/jpeg" => ImageFormat::Jpeg,
		"image/png" => ImageFormat::Png,
		_ => return Ok(None),
	};
	let (width, height) = bounded_size(bytes, mime)?;
	let max_pixels = u64::from(side) * u64::from(side);
	let needs_shrinking = bytes.len() > SHRINK_ABOVE_BYTES
		|| width > side
		|| height > side
		|| u64::from(width) * u64::from(height) > max_pixels;
	if !needs_shrinking {
		return Ok(None);
	}

	let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
	let mut limits = Limits::default();
	limits.max_image_width = Some(MAX_IMAGE_SIDE);
	limits.max_image_height = Some(MAX_IMAGE_SIDE);
	limits.max_alloc = Some(MAX_DECODE_ALLOC);
	reader.limits(limits);
	let mut decoder = reader.into_decoder().map_err(|_| UNPREPARED)?;
	let orientation = decoder.orientation().map_err(|_| UNPREPARED)?;
	let mut image = DynamicImage::from_decoder(decoder).map_err(|_| UNPREPARED)?;
	image.apply_orientation(orientation);

	// Down only: fit inside a side x side box, then inside the pixel cap.
	let (w, h) = (image.width(), image.height());
	let mut scale = f64::from(side) / f64::from(w.max(h));
	let area = f64::from(w) * f64::from(h);
	if area * scale * scale > DURABLE_PIXELS.min(max_pixels) as f64 {
		scale = (DURABLE_PIXELS.min(max_pixels) as f64 / area).sqrt();
	}
	let image = if scale < 1.0 {
		let tw = ((f64::from(w) * scale).floor() as u32).max(1);
		let th = ((f64::from(h) * scale).floor() as u32).max(1);
		image.resize_exact(tw, th, FilterType::Triangle)
	} else {
		image
	};
	let rgb = flatten(image);

	let mut out = Vec::new();
	let mut encoder = JpegEncoder::new_with_quality(&mut out, quality);
	encoder
		.encode_image(&rgb)
		.map_err(|_| UNPREPARED)?;
	if out.len() > MAX_OUTPUT_BYTES {
		return Err(ImageProblem("The prepared receipt photo is unexpectedly large."));
	}
	if out.len() >= bytes.len() {
		return Ok(None);
	}
	match image_size(&out, Compact::MIME) {
		Some((width, height))
			if width <= side
				&& height <= side
				&& u64::from(width) * u64::from(height) <= max_pixels =>
		{
			Ok(Some(Compact {
				bytes: out,
				width,
				height,
			}))
		}
		_ => Err(ImageProblem("The prepared receipt photo has unexpected dimensions.")),
	}
}

/// The most bytes a transient image handed to the reader may take.
const MAX_READABLE_BYTES: usize = 32 * 1024 * 1024;

/// An image a reader can open: a WebP becomes a transient PNG no larger
/// than the durable size, since Tesseract builds vary in WebP support.
/// JPEG and PNG come back unchanged. Nothing extra is kept.
pub(crate) fn image_for_reader(bytes: &[u8], mime: &str) -> Result<Vec<u8>, ImageProblem> {
	if mime != "image/webp" {
		return Ok(bytes.to_vec());
	}
	bounded_size(bytes, mime)?;
	let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::WebP);
	let mut limits = Limits::default();
	limits.max_image_width = Some(MAX_IMAGE_SIDE);
	limits.max_image_height = Some(MAX_IMAGE_SIDE);
	limits.max_alloc = Some(MAX_DECODE_ALLOC);
	reader.limits(limits);
	let malformed = ImageProblem("The WebP receipt is malformed.");
	let image = reader.decode().map_err(|_| malformed)?;
	let image = if image.width().max(image.height()) > DURABLE_SIDE {
		image.resize(DURABLE_SIDE, DURABLE_SIDE, FilterType::Triangle)
	} else {
		image
	};
	let mut png = Vec::new();
	DynamicImage::ImageRgb8(flatten(image))
		.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
		.map_err(|_| UNPREPARED)?;
	if png.len() > MAX_READABLE_BYTES {
		return Err(ImageProblem("The receipt photo is too large to read."));
	}
	Ok(png)
}

/// Flattens any transparency onto white, so a transparent PNG keeps a white
/// page rather than turning black.
fn flatten(image: DynamicImage) -> RgbImage {
	if !image.color().has_alpha() {
		return image.into_rgb8();
	}
	let rgba = image.into_rgba8();
	let mut rgb = RgbImage::new(rgba.width(), rgba.height());
	for (pixel, source) in rgb.pixels_mut().zip(rgba.pixels()) {
		let [r, g, b, alpha] = source.0;
		let alpha = u16::from(alpha);
		*pixel = Rgb([r, g, b].map(|channel| ((u16::from(channel) * alpha + 255 * (255 - alpha)) / 255) as u8));
	}
	rgb
}

/// The file name with its extension replaced, as the earlier server did.
pub(crate) fn with_extension(name: &str, extension: &str) -> String {
	match name.rfind('.') {
		Some(dot) if dot > 0 => format!("{}.{extension}", &name[..dot]),
		_ => format!("{name}.{extension}"),
	}
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
	Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn be16(bytes: &[u8], at: usize) -> Option<u16> {
	Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn le16(bytes: &[u8], at: usize) -> Option<u16> {
	Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

/// The PNG signature and the mandatory initial IHDR chunk.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
	if bytes.len() < 33
		|| be32(bytes, 0)? != 0x8950_4e47
		|| be32(bytes, 4)? != 0x0d0a_1a0a
		|| be32(bytes, 8)? != 13
		|| be32(bytes, 12)? != 0x4948_4452
	{
		return None;
	}
	Some((be32(bytes, 16)?, be32(bytes, 20)?))
}

/// Searches the JPEG header segments for a Start of Frame marker.
fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
	if bytes.len() < 4 || bytes[0] != 0xff || bytes[1] != 0xd8 {
		return None;
	}
	let mut offset = 2;
	while offset < bytes.len() && bytes[offset] == 0xff {
		offset += 1;
		while offset < bytes.len() && bytes[offset] == 0xff {
			offset += 1;
		}
		if offset + 2 >= bytes.len() {
			return None;
		}
		let marker = bytes[offset];
		offset += 1;
		let length = usize::from(be16(bytes, offset)?);
		if marker == 0xda || length < 2 || offset + length > bytes.len() {
			return None;
		}
		if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
			if length < 8 {
				return None;
			}
			return Some((
				u32::from(be16(bytes, offset + 5)?),
				u32::from(be16(bytes, offset + 3)?),
			));
		}
		offset += length;
	}
	None
}

/// The RIFF container and the first WebP image chunk.
fn webp_size(bytes: &[u8]) -> Option<(u32, u32)> {
	if bytes.len() < 30 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
		return None;
	}
	match &bytes[12..16] {
		// Lossy: the start code is followed by 14-bit width and height.
		b"VP8 " => {
			if bytes[23] != 0x9d || bytes[24] != 0x01 || bytes[25] != 0x2a {
				return None;
			}
			Some((
				u32::from(le16(bytes, 26)? & 0x3fff),
				u32::from(le16(bytes, 28)? & 0x3fff),
			))
		}
		// Lossless: one signature byte, then two packed 14-bit dimensions.
		b"VP8L" => {
			if bytes[20] != 0x2f {
				return None;
			}
			let packed = u32::from_le_bytes(bytes.get(21..25)?.try_into().ok()?);
			Some(((packed & 0x3fff) + 1, ((packed >> 14) & 0x3fff) + 1))
		}
		// Extended: 24-bit canvas dimensions minus one.
		b"VP8X" => {
			let width = u32::from(bytes[24]) | u32::from(bytes[25]) << 8 | u32::from(bytes[26]) << 16;
			let height = u32::from(bytes[27]) | u32::from(bytes[28]) << 8 | u32::from(bytes[29]) << 16;
			Some((width + 1, height + 1))
		}
		_ => None,
	}
}
