use std::sync::Arc;

use openbudget_reader_client::ReceiptCodes;
use openbudget_serverpod_client::receipt::MAX_RECEIPT_BYTES;

use crate::services::intake::Receipt;

#[cfg(any(
	test,
	all(
		target_arch = "wasm32",
		any(feature = "ios", feature = "android"),
		not(feature = "web")
	)
))]
mod scanner;

#[cfg(test)]
pub(crate) use scanner::TEST_SCAN_REPLY;

/// A receipt chosen, photographed or dropped, with its contents, before
/// anything is uploaded.
#[derive(Clone)]
pub(crate) struct SelectedFile {
	pub(crate) name: String,
	pub(crate) mime: &'static str,
	pub(crate) bytes: Arc<Vec<u8>>,
	pub(crate) receipt_qr_codes: ReceiptCodes,
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	preview: Option<Arc<browser::Preview>>,
}

impl SelectedFile {
	pub(crate) fn new(name: String, bytes: Vec<u8>) -> Result<Self, &'static str> {
		Self::from_bytes(name, Arc::new(bytes))
	}

	pub(crate) fn from_bytes(name: String, bytes: Arc<Vec<u8>>) -> Result<Self, &'static str> {
		if bytes.len() > MAX_RECEIPT_BYTES {
			return Err("Choose a receipt up to 12 MB.");
		}
		let (mime, extension) = if bytes.starts_with(b"%PDF-") {
			("application/pdf", "pdf")
		} else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
			("image/png", "png")
		} else if bytes.starts_with(b"\xff\xd8\xff") {
			("image/jpeg", "jpg")
		} else {
			return Err("Choose a JPEG, PNG or PDF receipt.");
		};
		let name: String = name
			.trim()
			.chars()
			.filter(|ch| !ch.is_control() && !matches!(ch, '/' | '\\'))
			.take(70)
			.collect();
		let name = if name.is_empty() {
			format!("Receipt.{extension}")
		} else {
			name
		};

		Ok(Self {
			name,
			mime,
			#[cfg(all(target_arch = "wasm32", feature = "web"))]
			preview: (mime != "application/pdf")
				.then(|| browser::Preview::new(&bytes, mime))
				.flatten()
				.map(Arc::new),
			bytes,
			receipt_qr_codes: ReceiptCodes::default(),
		})
	}
}

impl SelectedFile {
	/// Keeps the decoded QR values that belong to these exact image bytes.
	pub(crate) fn from_scanned(
		name: String,
		bytes: Arc<Vec<u8>>,
		receipt_qr_codes: ReceiptCodes,
	) -> Result<Self, &'static str> {
		let mut selected = Self::from_bytes(name, bytes)?;
		selected.receipt_qr_codes = receipt_qr_codes;
		Ok(selected)
	}

	/// Carries any scanner metadata along with the same receipt image.
	pub(crate) fn from_receipt(receipt: &Receipt) -> Result<Self, &'static str> {
		Self::from_scanned(
			receipt.name.clone(),
			Arc::clone(&receipt.bytes),
			receipt.receipt_qr_codes.clone(),
		)
	}

	/// The file as it arrives at the file door.
	pub(crate) fn into_incoming(self) -> crate::services::intake::Incoming {
		crate::services::intake::Incoming::File(crate::services::intake::IncomingFile {
			name: self.name,
			mime: Some(self.mime.to_owned()),
			size: self.bytes.len() as u64,
			bytes: Some(self.bytes),
			receipt_qr_codes: self.receipt_qr_codes,
		})
	}

	/// An address the page can show the image at, on the web.
	pub(crate) fn preview(&self) -> Option<&str> {
		#[cfg(all(target_arch = "wasm32", feature = "web"))]
		return self.preview.as_ref().map(|preview| preview.0.as_str());
		#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
		None
	}
}

pub(crate) fn can_take_photo() -> bool {
	cfg!(any(feature = "web", feature = "ios", feature = "android"))
}

#[derive(Clone, Copy)]
pub(super) enum Source {
	File,
	Camera,
}

#[cfg(test)]
thread_local! {
	pub(super) static TEST_PICKED: std::cell::RefCell<Option<Result<Option<SelectedFile>, &'static str>>> = const { std::cell::RefCell::new(None) };
	pub(crate) static TEST_OPENED: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
}

pub(super) fn pick(
	source: Source,
) -> impl Future<Output = Result<Option<SelectedFile>, &'static str>> {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	let started = browser::open(source);
	async move {
		#[cfg(test)]
		if let Some(selected) = TEST_PICKED.with(|current| current.borrow_mut().take()) {
			return selected;
		}
		#[cfg(test)]
		if matches!(source, Source::Camera)
			&& let Some(reply) = TEST_SCAN_REPLY.take()
		{
			let bytes = reply.await.map_err(|_| scanner::INVALID_SCAN)?;
			return scanner::selected(&bytes).map(Some);
		}
		#[cfg(all(target_arch = "wasm32", feature = "web"))]
		return picked(match started {
			Ok(future) => future.await,
			Err(error) => Err(error),
		});

		#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
		return match source {
			Source::File => picked(leptoskit_plugin_document_picker::pick(picker_options()).await),
			#[cfg(any(feature = "ios", feature = "android"))]
			Source::Camera => scanner::capture().await,
			#[cfg(not(any(feature = "ios", feature = "android")))]
			Source::Camera => Err("This picker is unavailable here. Try another option."),
		};

		#[cfg(not(all(target_arch = "wasm32", any(feature = "web", feature = "native"))))]
		{
			let _ = source;
			Err("File selection is unavailable here.")
		}
	}
}

#[cfg(target_arch = "wasm32")]
fn picker_options() -> leptoskit_plugin_document_picker::Options {
	leptoskit_plugin_document_picker::Options::new(MAX_RECEIPT_BYTES as u32)
		.expect("receipt limit fits the document picker")
}

#[cfg(target_arch = "wasm32")]
fn picked(
	result: Result<leptoskit_plugin_document_picker::Document, leptoskit_bridge::Error>,
) -> Result<Option<SelectedFile>, &'static str> {
	match result {
		Ok(document) => SelectedFile::new(document.name, document.bytes.to_vec()).map(Some),
		Err(error) => pick_error(error),
	}
}

#[cfg(target_arch = "wasm32")]
fn pick_error(error: leptoskit_bridge::Error) -> Result<Option<SelectedFile>, &'static str> {
	use leptoskit_bridge::Error;
	match error {
		Error::Cancelled => Ok(None),
		Error::PermissionDenied => Err("Access was blocked. Check permissions or choose a file."),
		Error::TooLarge => Err("Choose a receipt up to 12 MB."),
		Error::Unavailable => Err("This picker is unavailable here. Try another option."),
		_ => Err("Could not open the receipt. Try again or choose a different file."),
	}
}

/// Opens an HTTP(S) address the page cannot render itself, such as a private
/// original or a model's page. Native hosts present a dismissible in-app
/// browser when one is available and otherwise hand the address to the
/// system browser; the web build navigates the page.
pub(crate) async fn open_link(url: &str) -> Result<(), ()> {
	#[cfg(test)]
	if TEST_OPENED.with_borrow_mut(|opened| {
		opened
			.as_mut()
			.map(|opened| opened.push(url.to_owned()))
			.is_some()
	}) {
		return Ok(());
	}

	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	return web_sys::window()
		.ok_or(())?
		.location()
		.assign(url)
		.map_err(|_| ());

	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	{
		if in_app_browser(url).await {
			return Ok(());
		}
		use leptoskit_plugin_linking::Link;
		use leptoskit_plugin_linking::guest::Linking;
		let link = Link::parse(url).map_err(|_| ())?;
		return Linking::new()
			.map_err(|_| ())?
			.open(&link)
			.await
			.map_err(|_| ());
	}

	#[cfg(not(all(target_arch = "wasm32", any(feature = "web", feature = "native"))))]
	{
		let _ = url;
		Err(())
	}
}

/// A sheet the reader can close to come straight back to the receipt.
#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
async fn in_app_browser(url: &str) -> bool {
	use leptoskit_plugin_web_browser::Availability;
	use leptoskit_plugin_web_browser::Open;
	use leptoskit_plugin_web_browser::guest::WebBrowser;

	let Ok(open) = Open::url(url) else {
		return false;
	};
	let Ok(browser) = WebBrowser::new() else {
		return false;
	};
	if !matches!(browser.availability().await, Ok(Availability::Ready)) {
		return false;
	}
	browser.open(&open).await.is_ok()
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod browser {
	use leptoskit_bridge::Error;
	use leptoskit_plugin_document_picker::Document;
	use leptoskit_plugin_document_picker::web::read_file;
	use wasm_bindgen::JsCast;
	use wasm_bindgen::closure::Closure;
	use web_sys::Event;
	use web_sys::HtmlInputElement;

	use super::Source;
	use super::picker_options;

	pub(super) struct Preview(pub(super) String);

	impl Preview {
		pub(super) fn new(bytes: &[u8], mime: &str) -> Option<Self> {
			let parts = js_sys::Array::new();
			parts.push(&js_sys::Uint8Array::from(bytes));
			let options = web_sys::BlobPropertyBag::new();
			options.set_type(mime);
			let blob =
				web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).ok()?;
			web_sys::Url::create_object_url_with_blob(&blob)
				.ok()
				.map(Self)
		}
	}

	impl Drop for Preview {
		fn drop(&mut self) {
			let _ = web_sys::Url::revoke_object_url(&self.0);
		}
	}

	pub(super) fn open(
		source: Source,
	) -> Result<impl Future<Output = Result<Document, Error>>, Error> {
		let document = web_sys::window()
			.and_then(|window| window.document())
			.ok_or(Error::Unavailable)?;
		let input = document
			.create_element("input")
			.map_err(|_| Error::Native)?
			.dyn_into::<HtmlInputElement>()
			.map_err(|_| Error::Unavailable)?;
		input.set_type("file");
		input.set_hidden(true);
		input.set_accept(match source {
			Source::File => "image/jpeg,image/png,application/pdf,.jpg,.jpeg,.png,.pdf",
			Source::Camera => "image/jpeg,image/png",
		});
		if matches!(source, Source::Camera) {
			input
				.set_attribute("capture", "environment")
				.map_err(|_| Error::Native)?;
		}
		let (send_change, change) = futures::channel::oneshot::channel();
		let callback = Closure::once(move |_: Event| {
			let _ = send_change.send(());
		});
		input.set_onchange(Some(callback.as_ref().unchecked_ref()));
		let (send_cancel, cancel) = futures::channel::oneshot::channel();
		let cancel_callback = Closure::once(move |_: Event| {
			let _ = send_cancel.send(());
		});
		input
			.add_event_listener_with_callback("cancel", cancel_callback.as_ref().unchecked_ref())
			.map_err(|_| Error::Native)?;
		document
			.body()
			.ok_or(Error::Unavailable)?
			.append_child(&input)
			.map_err(|_| Error::Native)?;
		let guard = RemoveInput(input.clone());
		if js_sys::Reflect::get(input.as_ref(), &"showPicker".into())
			.is_ok_and(|method| method.is_function())
		{
			input.show_picker().map_err(|_| Error::PermissionDenied)?;
		} else {
			input.click();
		}

		Ok(async move {
			let (_guard, _change_callback, _cancel_callback) = (guard, callback, cancel_callback);

			if !matches!(
				futures::future::select(change, cancel).await,
				futures::future::Either::Left((Ok(()), _))
			) {
				return Err(Error::Cancelled);
			}
			let file = input
				.files()
				.and_then(|files| files.get(0))
				.ok_or(Error::Cancelled)?;
			read_file(&file, picker_options()).await
		})
	}

	struct RemoveInput(HtmlInputElement);
	impl Drop for RemoveInput {
		fn drop(&mut self) {
			self.0.set_onchange(None);
			self.0.remove();
		}
	}
}
