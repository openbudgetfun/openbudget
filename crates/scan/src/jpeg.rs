//! Just enough of a JPEG's header to place it on a PDF page.

use crate::ScanError;

/// What a page needs from a JPEG: its stored size, its colour channels and
/// the turn its camera recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Jpeg {
	pub width: u32,
	pub height: u32,
	/// 1 for greyscale, 3 for colour.
	pub components: u8,
	/// The EXIF orientation, 1 to 8, or 1 when the photo has none.
	pub orientation: u8,
}

impl Jpeg {
	/// Reads the frame header and any EXIF orientation of a whole JPEG.
	///
	/// The file must start with a start-of-image marker, end with an
	/// end-of-image marker and declare a frame before its first scan.
	pub fn read(bytes: &[u8]) -> Result<Self, ScanError> {
		if !bytes.starts_with(&[0xff, 0xd8]) || !bytes.ends_with(&[0xff, 0xd9]) {
			return Err(ScanError::NotJpeg);
		}
		let mut orientation = 1;
		let mut at = 2;
		loop {
			// Markers may be padded with fill bytes.
			if *bytes.get(at).ok_or(ScanError::NotJpeg)? != 0xff {
				return Err(ScanError::NotJpeg);
			}
			while bytes.get(at) == Some(&0xff) {
				at += 1;
			}
			let marker = *bytes.get(at).ok_or(ScanError::NotJpeg)?;
			at += 1;
			if matches!(marker, 0x01 | 0xd0..=0xd7) {
				continue;
			}
			if matches!(marker, 0xd8 | 0xd9 | 0xda) {
				// A scan or an end before any frame header.
				return Err(ScanError::NotJpeg);
			}
			let length = usize::from(u16::from_be_bytes([
				*bytes.get(at).ok_or(ScanError::NotJpeg)?,
				*bytes.get(at + 1).ok_or(ScanError::NotJpeg)?,
			]));
			let segment = bytes
				.get(at + 2..at + length)
				.filter(|_| length >= 2)
				.ok_or(ScanError::NotJpeg)?;
			match marker {
				0xe1 => {
					if let Some(found) = exif_orientation(segment) {
						orientation = found;
					}
				}
				// Every start-of-frame except the arithmetic and lossless
				// ones, which PDF viewers do not all draw.
				0xc0 | 0xc1 | 0xc2 => {
					let [_, h1, h2, w1, w2, components, ..] = *segment else {
						return Err(ScanError::NotJpeg);
					};
					let height = u32::from(u16::from_be_bytes([h1, h2]));
					let width = u32::from(u16::from_be_bytes([w1, w2]));
					if width == 0 || height == 0 {
						return Err(ScanError::NotJpeg);
					}
					if !matches!(components, 1 | 3) {
						return Err(ScanError::UnsupportedColour);
					}
					return Ok(Self {
						width,
						height,
						components,
						orientation,
					});
				}
				0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
					return Err(ScanError::NotJpeg);
				}
				_ => {}
			}
			at += length;
		}
	}

	/// The clockwise turn, in degrees, that shows the photo upright. A
	/// mirrored orientation keeps only its turn.
	pub(crate) fn orientation_degrees(&self) -> u16 {
		match self.orientation {
			3 | 4 => 180,
			5 | 6 => 90,
			7 | 8 => 270,
			_ => 0,
		}
	}
}

/// The orientation tag of IFD0 in an APP1 Exif segment.
fn exif_orientation(segment: &[u8]) -> Option<u8> {
	let tiff = segment.strip_prefix(b"Exif\0\0")?;
	let big = match tiff.get(..2)? {
		b"MM" => true,
		b"II" => false,
		_ => return None,
	};
	let u16_at = |at: usize| -> Option<u16> {
		let pair = [*tiff.get(at)?, *tiff.get(at + 1)?];
		Some(if big {
			u16::from_be_bytes(pair)
		} else {
			u16::from_le_bytes(pair)
		})
	};
	let u32_at = |at: usize| -> Option<u32> {
		let quad = [
			*tiff.get(at)?,
			*tiff.get(at + 1)?,
			*tiff.get(at + 2)?,
			*tiff.get(at + 3)?,
		];
		Some(if big {
			u32::from_be_bytes(quad)
		} else {
			u32::from_le_bytes(quad)
		})
	};
	if u16_at(2)? != 42 {
		return None;
	}
	let ifd = usize::try_from(u32_at(4)?).ok()?;
	let entries = usize::from(u16_at(ifd)?);
	for entry in 0..entries.min(256) {
		let at = ifd + 2 + entry * 12;
		if u16_at(at)? == 0x0112 {
			// A SHORT whose value sits in the entry's first two value bytes.
			let value = u16_at(at + 8)?;
			return u8::try_from(value)
				.ok()
				.filter(|value| (1..=8).contains(value));
		}
	}
	None
}
