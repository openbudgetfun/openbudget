//! The native receipt-file bridge: one picker reply, and one bounded stream.
//!
//! The picker copies a chosen file into app storage. A file small enough for
//! one bridge reply travels as bytes, exactly as before. A larger one returns
//! only its name, type, size and a token; the upload method streams that copy
//! from app storage straight to the capability the server issued. No large
//! bytes are decoded in the guest, so the old 4 MiB bridge ceiling no longer
//! decides what a person may choose.

use std::sync::Arc;

use openbudget_api::receipt::MAX_RECEIPT_BYTES;

use super::SelectedFile;
use crate::services::intake::StagedFile;

#[allow(dead_code)]
const PICK: u32 = 0;
#[allow(dead_code)]
const NAME: &str = "receipt-file";
const INVALID: &str = "Could not open the receipt. Try again or choose a different file.";

/// What one native pick returned.
#[allow(dead_code)]
pub(crate) enum PickedFile {
	Bytes {
		name: String,
		mime: String,
		bytes: Vec<u8>,
	},
	Staged(StagedFile),
	TooLarge {
		name: String,
		mime: String,
		size: u64,
	},
}

impl PickedFile {
	/// The chosen original as the rest of the app handles it.
	#[cfg_attr(
		not(all(
			target_arch = "wasm32",
			feature = "native",
			any(feature = "ios", feature = "android"),
			not(feature = "web")
		)),
		allow(dead_code)
	)]
	pub(crate) fn into_selected(self) -> Result<Option<SelectedFile>, &'static str> {
		Ok(Some(match self {
			Self::Bytes { name, bytes, .. } => SelectedFile::from_bytes(name, Arc::new(bytes))?,
			Self::Staged(staged) => SelectedFile::from_staged(staged)?,
			Self::TooLarge { size, .. } => {
				return Err(if size > MAX_RECEIPT_BYTES as u64 {
					"Choose a receipt up to 12 MB."
				} else {
					INVALID
				});
			}
		}))
	}
}

/// Asks the host for one bounded file, which it copies into app storage.
pub(crate) async fn pick(limit: u32) -> Result<Option<PickedFile>, &'static str> {
	#[cfg(not(all(target_arch = "wasm32", feature = "native", not(feature = "web"))))]
	let _ = limit;
	#[cfg(test)]
	if let Some(reply) = TEST_PICK_REPLY.with_borrow_mut(Option::take) {
		return reply;
	}

	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	{
		use leptoskit_bridge::Error;
		use leptoskit_bridge::MethodId;
		use leptoskit_bridge::guest::Client;

		let client = Client::new(NAME).map_err(|_| INVALID)?;
		let reply = client
			.call(MethodId(PICK), &limit.to_le_bytes())
			.map_err(|_| INVALID)?
			.await;
		return match reply {
			Ok(bytes) => decode(&bytes).map(Some),
			Err(Error::Cancelled) => Ok(None),
			Err(Error::TooLarge) => Err("Choose a receipt up to 12 MB."),
			Err(Error::PermissionDenied) => {
				Err("Access was blocked. Check permissions or choose a file.")
			}
			Err(Error::Unavailable) => Err("This picker is unavailable here. Try another option."),
			Err(_) => Err(INVALID),
		};
	}

	#[allow(unreachable_code)]
	Err("This picker is unavailable here. Try another option.")
}

fn decode(reply: &[u8]) -> Result<PickedFile, &'static str> {
	use leptoskit_bridge::codec::Decoder;

	let mut decoder = Decoder::new(reply);
	let kind = decoder.u32().map_err(|_| INVALID)?;
	let name = decoder.string().map_err(|_| INVALID)?.to_owned();
	let mime = decoder.string().map_err(|_| INVALID)?.to_owned();
	let low = u64::from(decoder.u32().map_err(|_| INVALID)?);
	let high = u64::from(decoder.u32().map_err(|_| INVALID)?);
	let size = low | (high << 32);

	if name.is_empty() || name.len() > 4096 || mime.len() > 256 {
		return Err(INVALID);
	}
	let mime = if mime.is_empty() {
		match name
			.rsplit_once('.')
			.map(|(_, ext)| ext.to_ascii_lowercase())
		{
			Some(ext) if matches!(ext.as_str(), "jpg" | "jpeg") => "image/jpeg".to_owned(),
			Some(ext) if ext == "png" => "image/png".to_owned(),
			Some(ext) if ext == "pdf" => "application/pdf".to_owned(),
			_ => "application/octet-stream".to_owned(),
		}
	} else {
		mime.to_ascii_lowercase()
	};

	match kind {
		0 => {
			let bytes = decoder.bytes().map_err(|_| INVALID)?.to_vec();
			decoder.finish().map_err(|_| INVALID)?;
			if bytes.is_empty() || bytes.len() as u64 != size || bytes.len() > MAX_RECEIPT_BYTES {
				return Err(INVALID);
			}
			Ok(PickedFile::Bytes { name, mime, bytes })
		}
		1 => {
			let token = decoder.string().map_err(|_| INVALID)?.to_owned();
			decoder.finish().map_err(|_| INVALID)?;
			if token.is_empty() || token.len() > 128 || size == 0 || size > MAX_RECEIPT_BYTES as u64
			{
				return Err(INVALID);
			}
			Ok(PickedFile::Staged(StagedFile {
				name,
				mime,
				size,
				token,
			}))
		}
		2 => {
			decoder.finish().map_err(|_| INVALID)?;
			if size <= MAX_RECEIPT_BYTES as u64 {
				return Err(INVALID);
			}
			Ok(PickedFile::TooLarge { name, mime, size })
		}
		_ => Err(INVALID),
	}
}

/// Drops the native copy once its original is safely kept. Failure is
/// harmless: the file lives in the app cache and the system may clear it.
pub(crate) async fn forget(token: &str) {
	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	{
		use leptoskit_bridge::MethodId;
		use leptoskit_bridge::guest::Client;

		let Ok(client) = Client::new(NAME) else {
			return;
		};
		let mut payload = Vec::with_capacity(token.len() + 4);
		payload.extend_from_slice(&(token.len() as u32).to_le_bytes());
		payload.extend_from_slice(token.as_bytes());
		if let Ok(call) = client.call(MethodId(2), &payload) {
			let _ = call.await;
		}
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "native", not(feature = "web"))))]
	{
		let _ = token;
	}
}

#[cfg(test)]
thread_local! {
	static TEST_PICK_REPLY: std::cell::RefCell<Option<Result<Option<PickedFile>, &'static str>>> =
		const { std::cell::RefCell::new(None) };
	static TEST_UPLOAD: std::cell::RefCell<Option<Vec<u8>>> = const { std::cell::RefCell::new(None) };
	/// The exact bytes the test upload sent, after the loopback server read them.
	pub(crate) static TEST_UPLOADED: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub(crate) fn expect_pick(reply: Vec<u8>) {
	TEST_PICK_REPLY.with_borrow_mut(|current| *current = Some(Ok(Some(decode(&reply).unwrap()))));
}

#[cfg(test)]
pub(crate) fn expect_upload(bytes: Vec<u8>) {
	TEST_UPLOAD.with_borrow_mut(|current| *current = Some(bytes));
}

#[cfg(test)]
pub(crate) async fn test_upload(url: &str, size: u64) -> Result<(), &'static str> {
	let bytes = TEST_UPLOAD
		.with_borrow_mut(Option::take)
		.ok_or("The test did not stage any bytes.")?;
	if bytes.len() as u64 != size {
		return Err("The test staged the wrong number of bytes.");
	}
	let url = url.to_owned();
	let sent = bytes.clone();
	tokio::task::spawn_blocking(move || post(&url, &sent))
		.await
		.map_err(|_| "The test upload did not finish.")?
		.map_err(|_| "The test upload was refused.")?;
	TEST_UPLOADED.with_borrow_mut(|uploaded| *uploaded = bytes);
	Ok(())
}

#[cfg(test)]
fn post(url: &str, bytes: &[u8]) -> Result<(), ()> {
	use std::io::Read;
	use std::io::Write;
	use std::net::TcpStream;

	let (authority, path) = url
		.strip_prefix("http://")
		.ok_or(())?
		.split_once('/')
		.ok_or(())?;
	let mut stream = TcpStream::connect(authority).map_err(|_| ())?;
	stream
		.set_read_timeout(Some(std::time::Duration::from_secs(3)))
		.map_err(|_| ())?;
	write!(
		stream,
		"POST /{path} HTTP/1.1\r\nHost: {authority}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
		bytes.len()
	)
	.map_err(|_| ())?;
	stream.write_all(bytes).map_err(|_| ())?;
	let mut response = String::new();
	stream.read_to_string(&mut response).map_err(|_| ())?;
	if response.starts_with("HTTP/1.1 200") || response.starts_with("HTTP/1.1 204") {
		Ok(())
	} else {
		Err(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn envelope(kind: u32, name: &str, mime: &str, size: u64, rest: &[u8]) -> Vec<u8> {
		let mut out = Vec::new();
		out.extend_from_slice(&kind.to_le_bytes());
		for text in [name, mime] {
			out.extend_from_slice(&(text.len() as u32).to_le_bytes());
			out.extend_from_slice(text.as_bytes());
		}
		out.extend_from_slice(&(size as u32).to_le_bytes());
		out.extend_from_slice(&((size >> 32) as u32).to_le_bytes());
		if kind == 0 {
			out.extend_from_slice(&(rest.len() as u32).to_le_bytes());
		}
		out.extend_from_slice(rest);
		out
	}

	#[test]
	fn reads_small_bytes_and_large_tokens_without_moving_the_file() {
		let bytes = b"\xff\xd8\xffsmall";
		let picked = decode(&envelope(
			0,
			"small.jpg",
			"image/jpeg",
			bytes.len() as u64,
			bytes,
		))
		.unwrap();
		match picked {
			PickedFile::Bytes {
				name, bytes: got, ..
			} => {
				assert_eq!(name, "small.jpg");
				assert_eq!(got, bytes);
			}
			_ => panic!("not bytes"),
		}

		let mut token = Vec::new();
		let token_text = "1234-abcd";
		token.extend_from_slice(&(token_text.len() as u32).to_le_bytes());
		token.extend_from_slice(token_text.as_bytes());
		let picked = decode(&envelope(1, "Camera.JPG", "", 8 * 1024 * 1024, &token)).unwrap();
		match picked {
			PickedFile::Staged(staged) => {
				assert_eq!(staged.mime, "image/jpeg");
				assert_eq!(staged.size, 8 * 1024 * 1024);
				assert_eq!(staged.token, token_text);
			}
			_ => panic!("not staged"),
		}

		let picked = decode(&envelope(
			2,
			"Huge.png",
			"image/png",
			12 * 1024 * 1024 + 1,
			&[],
		))
		.unwrap();
		assert!(
			matches!(picked, PickedFile::TooLarge { size, .. } if size == 12 * 1024 * 1024 + 1)
		);
	}

	#[test]
	fn rejects_truncated_trailing_and_mismatched_sizes() {
		let good = envelope(0, "a.jpg", "image/jpeg", 3, b"abc");
		for len in 0..good.len() {
			assert!(decode(&good[..len]).is_err(), "{len}");
		}
		let mut trailing = good.clone();
		trailing.push(0);
		assert!(decode(&trailing).is_err());
		assert!(decode(&envelope(0, "a.jpg", "image/jpeg", 4, b"abc")).is_err());
		assert!(decode(&envelope(0, "a.jpg", "image/jpeg", 0, b"")).is_err());
		assert!(decode(&envelope(1, "a.jpg", "image/jpeg", 0, b"\0\0\0\0")).is_err());
		assert!(decode(&envelope(3, "a.jpg", "image/jpeg", 1, b"")).is_err());
	}
}
