//! The mobile receipt camera's single JPEG and decoded QR result.

use openbudget_reader_client::MAX_RECEIPT_CODE_BYTES;
use openbudget_reader_client::MAX_RECEIPT_CODES;
use openbudget_reader_client::ReceiptCodes;
use openbudget_serverpod_client::receipt::MAX_RECEIPT_BYTES;

use super::SelectedFile;

const PHOTO_NAME: &str = "Receipt photo.jpg";
pub(super) const INVALID_SCAN: &str =
	"Could not read the captured photo. Try again or choose a file.";

#[cfg(test)]
thread_local! {
	/// Drives the native reply decoder while a capture is pending in a screen test.
	pub(crate) static TEST_SCAN_REPLY: std::cell::RefCell<Option<futures::channel::oneshot::Receiver<Vec<u8>>>> =
		const { std::cell::RefCell::new(None) };
}

/// Decode the native envelope before exposing its JPEG or any code to the app.
pub(super) fn selected(payload: &[u8]) -> Result<SelectedFile, &'static str> {
	let (length, mut payload) = payload.split_first_chunk().ok_or(INVALID_SCAN)?;
	let length = u32::from_le_bytes(*length) as usize;
	if !(1..=MAX_RECEIPT_BYTES).contains(&length) {
		return Err(INVALID_SCAN);
	}
	let jpeg = payload.split_off(..length).ok_or(INVALID_SCAN)?;
	if !jpeg.starts_with(b"\xff\xd8\xff") {
		return Err(INVALID_SCAN);
	}

	let count = usize::from(*payload.split_off_first().ok_or(INVALID_SCAN)?);
	if count > MAX_RECEIPT_CODES {
		return Err(INVALID_SCAN);
	}
	let mut codes = Vec::with_capacity(count);
	for _ in 0..count {
		let (length, remaining) = payload.split_first_chunk().ok_or(INVALID_SCAN)?;
		let length = usize::from(u16::from_le_bytes(*length));
		payload = remaining;
		if !(1..=MAX_RECEIPT_CODE_BYTES).contains(&length) {
			return Err(INVALID_SCAN);
		}
		let code = payload.split_off(..length).ok_or(INVALID_SCAN)?;
		codes.push(str::from_utf8(code).map_err(|_| INVALID_SCAN)?.to_owned());
	}
	if !payload.is_empty() {
		return Err(INVALID_SCAN);
	}

	let codes = ReceiptCodes::new(codes).map_err(|_| INVALID_SCAN)?;
	let mut selected = SelectedFile::new(PHOTO_NAME.into(), jpeg.to_vec())?;
	selected.receipt_qr_codes = codes;
	Ok(selected)
}

/// Calls the scanner first and uses the older camera only if it is unavailable.
#[cfg(all(
	target_arch = "wasm32",
	any(feature = "ios", feature = "android"),
	not(feature = "web")
))]
pub(super) async fn capture() -> Result<Option<SelectedFile>, &'static str> {
	use leptoskit_bridge::Error;
	use leptoskit_bridge::MethodId;
	use leptoskit_bridge::guest::Client;

	let client = match Client::new("receipt-camera") {
		Ok(client) => client,
		Err(error) => return super::pick_error(error),
	};
	let scan = match client.call(MethodId(1), &[]) {
		Ok(reply) => reply.await,
		Err(error) => Err(error),
	};
	match scan {
		Ok(payload) => selected(&payload).map(Some),
		Err(Error::Unavailable) => {
			let reply = match client.call(MethodId(0), &[]) {
				Ok(call) => call.await,
				Err(error) => Err(error),
			};
			match reply {
				Ok(jpeg) => SelectedFile::new(PHOTO_NAME.into(), jpeg.to_vec()).map(Some),
				Err(error) => super::pick_error(error),
			}
		}
		Err(error) => super::pick_error(error),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn scanner_decodes_only_a_bounded_jpeg_and_exact_distinct_utf8_values() {
		let jpeg = b"\xff\xd8\xff\xd9";
		let mut photo = (jpeg.len() as u32).to_le_bytes().to_vec();
		photo.extend_from_slice(jpeg);
		let envelope = |rest: &[u8]| [photo.as_slice(), rest].concat();
		let valid = selected(&envelope(b"\x02\x02\0 a\x01\0a")).unwrap();
		assert_eq!(
			valid.bytes.as_ref().map(|bytes| bytes.as_slice()),
			Some(&jpeg[..])
		);
		assert_eq!(
			valid.receipt_qr_codes,
			ReceiptCodes::new(vec![" a".into(), "a".into()]).unwrap(),
		);
		assert!(
			selected(&envelope(b"\0"))
				.unwrap()
				.receipt_qr_codes
				.is_empty()
		);

		for malformed in [
			vec![],
			0u32.to_le_bytes().to_vec(),
			(MAX_RECEIPT_BYTES as u32 + 1).to_le_bytes().to_vec(),
			b"\x03\0\0\0PNG\0".to_vec(),
			envelope(b""),
			envelope(b"\x05"),
			envelope(b"\0\0"),
			envelope(b"\x01\0\0"),
			envelope(b"\x01\x01\x08"),
			envelope(b"\x01\x02\0a"),
			envelope(b"\x01\x01\0\xff"),
			envelope(b"\x02\x01\0a\x01\0a"),
		] {
			assert!(
				matches!(selected(&malformed), Err(INVALID_SCAN)),
				"{malformed:?}"
			);
		}
	}
}
