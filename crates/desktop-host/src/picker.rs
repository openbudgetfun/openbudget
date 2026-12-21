//! The guest's `document-picker` call answered with LeptosKit's own desktop
//! picker. The person chooses one file in the system dialog, attached to the
//! app's window; the guest receives its name and at most the bytes it asked
//! for, never a path.
//!
//! Install it on a worker: the call waits for as long as the person keeps
//! the dialog open.

use leptoskit_bridge::Bytes;
use leptoskit_bridge::Error;
use leptoskit_bridge::MethodId;
use leptoskit_bridge::Plugin;
use leptoskit_bridge::codec::Encoder;
use leptoskit_plugin_document_picker::Document;
use leptoskit_plugin_document_picker::NAME;
use leptoskit_plugin_document_picker::Options;
use leptoskit_plugin_document_picker::PICK;
use leptoskit_plugin_document_picker::desktop;
use leptoskit_plugin_document_picker::desktop::HasDisplayHandle;
use leptoskit_plugin_document_picker::desktop::HasWindowHandle;

const METHODS: &[MethodId] = &[MethodId(PICK)];

/// Answers `document-picker` for the window `parent`.
pub struct DocumentPicker<P> {
	parent: P,
}

impl<P> DocumentPicker<P> {
	/// A picker whose dialogs belong to `parent`.
	pub fn new(parent: P) -> Self {
		Self { parent }
	}
}

impl<P: HasWindowHandle + HasDisplayHandle> Plugin for DocumentPicker<P> {
	fn name(&self) -> &'static str {
		NAME
	}

	fn methods(&self) -> &'static [MethodId] {
		METHODS
	}

	fn invoke(&mut self, method: MethodId, payload: Bytes) -> Result<Bytes, Error> {
		if method != MethodId(PICK) {
			return Err(Error::Unavailable);
		}
		let options = decode_options(&payload)?;
		let document = futures::executor::block_on(desktop::pick(&self.parent, options))?;
		encode(&document)
	}
}

/// The request: one little-endian `u32` content limit.
fn decode_options(payload: &[u8]) -> Result<Options, Error> {
	let limit: [u8; 4] = payload.try_into().map_err(|_| Error::InvalidArgument)?;
	Options::new(u32::from_le_bytes(limit))
}

/// The reply the guest's `pick` decodes: name, MIME type (empty: the desktop
/// picker does not know it) and the bytes, each length-prefixed.
fn encode(document: &Document) -> Result<Bytes, Error> {
	let mime = document.mime_type.as_deref().unwrap_or_default();
	let mut out =
		Encoder::with_capacity(12 + document.name.len() + mime.len() + document.bytes.len());
	out.bytes(document.name.as_bytes())?;
	out.bytes(mime.as_bytes())?;
	out.bytes(&document.bytes)?;
	Ok(out.finish())
}

#[cfg(test)]
mod tests {
	use leptoskit_plugin_document_picker::MAX_BYTES;
	use raw_window_handle::DisplayHandle;
	use raw_window_handle::HandleError;
	use raw_window_handle::WindowHandle;

	use super::*;

	/// A parent with no native window: the picker must refuse before any
	/// dialog could open.
	struct Unavailable;

	impl HasWindowHandle for Unavailable {
		fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
			Err(HandleError::Unavailable)
		}
	}

	impl HasDisplayHandle for Unavailable {
		fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
			Err(HandleError::Unavailable)
		}
	}

	#[test]
	fn the_reply_is_what_the_guest_decodes() {
		let document = Document {
			name: "statement.csv".into(),
			mime_type: None,
			bytes: Bytes::from_static(b"date,amount\n"),
		};
		let reply = encode(&document).unwrap();
		let decoded = Document::decode(reply, Options::default()).unwrap();
		assert_eq!(decoded, document);
	}

	#[test]
	fn malformed_and_oversized_requests_are_refused_before_any_dialog() {
		let mut picker = DocumentPicker::new(Unavailable);
		assert_eq!(picker.name(), "document-picker");
		for payload in [&[][..], &[1, 0, 0], &[1, 0, 0, 0, 0]] {
			assert_eq!(
				picker.invoke(MethodId(PICK), Bytes::copy_from_slice(payload)),
				Err(Error::InvalidArgument)
			);
		}
		assert_eq!(
			picker.invoke(
				MethodId(PICK),
				Bytes::copy_from_slice(&(MAX_BYTES + 1).to_le_bytes())
			),
			Err(Error::TooLarge)
		);
		assert_eq!(
			picker.invoke(MethodId(7), Bytes::new()),
			Err(Error::Unavailable)
		);
	}

	#[test]
	fn a_window_without_a_native_handle_is_unavailable() {
		let mut picker = DocumentPicker::new(Unavailable);
		assert_eq!(
			picker.invoke(MethodId(PICK), Bytes::copy_from_slice(&4u32.to_le_bytes())),
			Err(Error::Unavailable)
		);
	}
}
