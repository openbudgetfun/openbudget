use std::sync::Arc;

use openbudget_reader_client::ReceiptCodes;
use openbudget_api::receipt::MAX_RECEIPT_BYTES;

use crate::services::intake::Receipt;
use crate::services::intake::StagedFile;
use crate::services::session::Session;
use crate::services::session::SessionError;
use openbudget_api::Error;
use openbudget_api::ServerException;
use openbudget_api::receipt::UploadRefusal;
use openbudget_messages::En;
use openbudget_messages::Messages;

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

#[cfg(any(
	test,
	all(
		target_arch = "wasm32",
		any(feature = "ios", feature = "android"),
		not(feature = "web")
	)
))]
mod native;

#[cfg(any(
	test,
	all(
		target_arch = "wasm32",
		any(feature = "ios", feature = "android"),
		not(feature = "web")
	)
))]
pub(crate) use native::PickedFile;

/// A receipt chosen, photographed or dropped, before anything is uploaded.
///
/// Small files carry their bytes, as they always have. A file too large for
/// one bridge reply is copied by the native picker into app storage and
/// carried as a [`StagedFile`] token; nothing is read into the guest and the
/// original is streamed to the server only after the person chooses to keep
/// it.
#[derive(Clone)]
pub(crate) struct SelectedFile {
	pub(crate) name: String,
	pub(crate) mime: &'static str,
	pub(crate) bytes: Option<Arc<Vec<u8>>>,
	pub(crate) staged: Option<StagedFile>,
	pub(crate) receipt_qr_codes: ReceiptCodes,
	/// Shared by clones, so a stale screen cannot upload another pick's file.
	id: Arc<()>,
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	preview: Option<Arc<browser::Preview>>,
}

/// The name a receipt shows: no path, no control characters, and a name
/// even when the host gave none.
fn clean_name(name: &str, mime: &str) -> String {
	let clean: String = name
		.trim()
		.chars()
		.filter(|ch| !ch.is_control() && !matches!(ch, '/' | '\\'))
		.take(70)
		.collect();
	if clean.is_empty() {
		let extension = match mime {
			"application/pdf" => "pdf",
			"image/png" => "png",
			_ => "jpg",
		};
		format!("Receipt.{extension}")
	} else {
		clean
	}
}

impl SelectedFile {
	#[cfg_attr(
		not(any(
			test,
			all(target_arch = "wasm32", any(feature = "web", feature = "native"))
		)),
		allow(dead_code)
	)]
	pub(crate) fn new(name: String, bytes: Vec<u8>) -> Result<Self, &'static str> {
		Self::from_bytes(name, Arc::new(bytes))
	}

	pub(crate) fn from_bytes(name: String, bytes: Arc<Vec<u8>>) -> Result<Self, &'static str> {
		if bytes.len() > MAX_RECEIPT_BYTES {
			return Err("Choose a receipt up to 12 MB.");
		}
		let mime = if bytes.starts_with(b"%PDF-") {
			"application/pdf"
		} else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
			"image/png"
		} else if bytes.starts_with(b"\xff\xd8\xff") {
			"image/jpeg"
		} else {
			return Err("Choose a JPEG, PNG or PDF receipt.");
		};
		let name = clean_name(&name, mime);

		Ok(Self {
			name,
			mime,
			#[cfg(all(target_arch = "wasm32", feature = "web"))]
			preview: (mime != "application/pdf")
				.then(|| browser::Preview::new(&bytes, mime))
				.flatten()
				.map(Arc::new),
			bytes: Some(bytes),
			staged: None,
			receipt_qr_codes: ReceiptCodes::default(),
			id: Arc::new(()),
		})
	}

	/// A file the native picker copied into app storage. Its type comes from
	/// the picker, and its exact size is known without reading its bytes.
	pub(crate) fn from_staged(staged: StagedFile) -> Result<Self, &'static str> {
		if staged.size == 0 || staged.size > MAX_RECEIPT_BYTES as u64 {
			return Err("Choose a receipt up to 12 MB.");
		}
		if staged.token.is_empty() {
			return Err("Could not open the receipt. Try again or choose a different file.");
		}
		let mime = match staged.mime.as_str() {
			"application/pdf" => "application/pdf",
			"image/png" => "image/png",
			"image/jpeg" => "image/jpeg",
			_ => return Err("Choose a JPEG, PNG or PDF receipt."),
		};
		let name = clean_name(&staged.name, mime);
		Ok(Self {
			name,
			mime,
			bytes: None,
			staged: Some(StagedFile {
				name: staged.name,
				mime: staged.mime,
				size: staged.size,
				token: staged.token,
			}),
			receipt_qr_codes: ReceiptCodes::default(),
			id: Arc::new(()),
			#[cfg(all(target_arch = "wasm32", feature = "web"))]
			preview: None,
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
		if let Some(bytes) = &receipt.bytes {
			return Self::from_scanned(
				receipt.name.clone(),
				Arc::clone(bytes),
				receipt.receipt_qr_codes.clone(),
			);
		}
		if let Some(staged) = &receipt.staged {
			let mut selected = Self::from_staged(StagedFile {
				name: receipt.name.clone(),
				mime: receipt.mime.to_owned(),
				size: staged.size,
				token: staged.token.clone(),
			})?;
			selected.name = receipt.name.clone();
			return Ok(selected);
		}
		Err("Could not open the receipt. Try again or choose a different file.")
	}

	/// The original's exact size, whether it crossed the bridge or not.
	pub(crate) fn size(&self) -> u64 {
		match &self.bytes {
			Some(bytes) => bytes.len() as u64,
			None => self.staged.as_ref().map_or(0, |staged| staged.size),
		}
	}

	/// Whether these two handles name the same chosen original.
	pub(crate) fn same_choice(&self, other: &Self) -> bool {
		Arc::ptr_eq(&self.id, &other.id)
	}

	/// Drops the native copy once the server has kept it.
	#[cfg(any(
		test,
		all(
			target_arch = "wasm32",
			any(feature = "ios", feature = "android"),
			not(feature = "web")
		)
	))]
	pub(crate) async fn forget_staged(&self) {
		if let Some(staged) = &self.staged {
			native::forget(&staged.token).await;
		}
	}

	#[cfg(not(any(
		test,
		all(
			target_arch = "wasm32",
			any(feature = "ios", feature = "android"),
			not(feature = "web")
		)
	)))]
	pub(crate) async fn forget_staged(&self) {}

	/// The file as it arrives at the file door.
	pub(crate) fn into_incoming(self) -> crate::services::intake::Incoming {
		let size = self.size();
		crate::services::intake::Incoming::File(crate::services::intake::IncomingFile {
			name: self.name,
			mime: Some(self.mime.to_owned()),
			size,
			bytes: self.bytes,
			staged: self.staged,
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

/// Where a chosen original goes: a book entry, or the personal receipt
/// inbox that Jot keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Upload {
	Books,
	Inbox,
}

/// Uploads `file` and returns its stage ID. The server is first asked for
/// one private capability; small files then send their bytes through the
/// client, and a staged file lets the native picker stream the copied file
/// straight to storage, so no large bytes cross the bridge. Keeping the two
/// steps apart lets the message say which one failed and why.
pub(crate) async fn upload(
	session: &Session,
	entity_id: &str,
	file: &SelectedFile,
	destination: Upload,
) -> Result<String, &'static str> {
	let generation = session.generation();
	let size = match (&file.bytes, &file.staged) {
		(Some(bytes), _) => bytes.len() as u64,
		(None, Some(staged)) => staged.size,
		(None, None) => return Err(En.receipt_upload_failed()),
	};
	let begin_entity_id = entity_id.to_owned();
	let name = file.name.clone();
	let mime = file.mime;
	let staging = session
		.request(move |client, token| {
			let entity_id = begin_entity_id.clone();
			let name = name.clone();
			async move {
				match destination {
					Upload::Books => {
						client
							.begin_upload(&token, &entity_id, &name, mime, size as usize)
							.await
					}
					Upload::Inbox => {
						client
							.begin_inbox_upload(&token, &entity_id, &name, mime, size as usize)
							.await
					}
				}
			}
		})
		.await
		.map_err(|error| begin_refusal(&error))?;

	let sent = match (&file.bytes, &file.staged) {
		(Some(bytes), _) => {
			session
				.client()
				.send_upload(&staging, bytes)
				.await
				.map_err(|error| sent_refusal(&error))
		}
		(None, Some(staged)) => {
			let origin = session.client().api_origin();
			native_upload(&origin, &staging.upload_url, &staged.token, size).await
		}
		(None, None) => Err(En.receipt_upload_failed()),
	};
	let same_session = session.generation() == generation;
	if !same_session {
		return Err(En.receipt_upload_signed_out());
	}
	if let Err(message) = sent {
		discard_stage(
			session,
			generation,
			entity_id.to_owned(),
			&staging.receipt_id,
			destination,
		)
		.await;
		return Err(message);
	}
	Ok(staging.receipt_id)
}

/// Why the server would not open an upload, in words that say what to do.
pub(crate) fn begin_refusal(error: &SessionError) -> &'static str {
	match error {
		SessionError::SignedOut | SessionError::Changed => En.receipt_upload_signed_out(),
		SessionError::Request(Error::Transport) => En.receipt_upload_offline(),
		SessionError::Request(Error::Server {
			exception: Some(ServerException::Forbidden),
			..
		}) => En.receipt_upload_role(),
		SessionError::Request(Error::Server {
			exception: Some(ServerException::Validation),
			..
		}) => En.receipt_upload_rejected(),
		SessionError::Request(Error::Server {
			exception: Some(ServerException::NotFound),
			..
		}) => En.receipt_upload_budget_gone(),
		_ => En.receipt_upload_failed(),
	}
}

/// Why storage refused the bytes, from the capability's status.
pub(crate) fn sent_refusal(error: &Error) -> &'static str {
	match UploadRefusal::of(error) {
		Some(UploadRefusal::Expired) => En.receipt_upload_expired(),
		Some(UploadRefusal::AlreadyUploaded) => En.receipt_upload_already_sent(),
		Some(UploadRefusal::SizeChanged) => En.receipt_upload_size_changed(),
		Some(UploadRefusal::TooLarge) => En.receipt_upload_too_large(),
		None if matches!(error, Error::Transport) => En.receipt_upload_offline(),
		None => En.receipt_upload_failed(),
	}
}

async fn discard_stage(
	session: &Session,
	generation: u64,
	entity_id: String,
	receipt_id: &str,
	destination: Upload,
) {
	let receipt_id = receipt_id.to_owned();
	let _ = session
		.request_once(generation, move |client, token| {
			let entity_id = entity_id.clone();
			let receipt_id = receipt_id.clone();
			async move {
				match destination {
					Upload::Books => {
						client
							.discard_receipt(&token, &entity_id, &receipt_id)
							.await
					}
					Upload::Inbox => {
						client
							.discard_inbox_upload(&token, &entity_id, &receipt_id)
							.await
					}
				}
			}
		})
		.await;
}

#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
async fn native_upload(
	origin: &str,
	url: &str,
	token: &str,
	size: u64,
) -> Result<(), &'static str> {
	use leptoskit_bridge::Error;
	use leptoskit_bridge::MethodId;
	use leptoskit_bridge::guest::Client;

	const UPLOAD: u32 = 1;
	// The native hosts report a refused status as a native failure, so
	// this path cannot name the refusal the way `sent_refusal` does.
	let invalid = En.receipt_upload_failed();

	let client = Client::new("receipt-file").map_err(|_| invalid)?;
	let mut payload = Vec::with_capacity(origin.len() + url.len() + token.len() + 24);
	for text in [origin, url, token] {
		let length = u32::try_from(text.len()).map_err(|_| invalid)?;
		payload.extend_from_slice(&length.to_le_bytes());
		payload.extend_from_slice(text.as_bytes());
	}
	payload.extend_from_slice(&(size as u32).to_le_bytes());
	payload.extend_from_slice(&((size >> 32) as u32).to_le_bytes());
	let reply = client
		.call(MethodId(UPLOAD), &payload)
		.map_err(|_| invalid)?
		.await
		.map_err(|error| {
			match error {
				Error::TooLarge => En.receipt_upload_too_large(),
				Error::PermissionDenied => En.receipt_upload_blocked(),
				Error::Cancelled => En.receipt_upload_cancelled(),
				_ => invalid,
			}
		})?;
	if reply.len() != 8 {
		return Err(invalid);
	}
	let sent = u64::from_le_bytes(reply[..8].try_into().map_err(|_| invalid)?);
	if sent != size {
		return Err(invalid);
	}
	Ok(())
}

#[cfg(test)]
async fn native_upload(
	_origin: &str,
	url: &str,
	_token: &str,
	size: u64,
) -> Result<(), &'static str> {
	native::test_upload(url, size).await
}

#[cfg(not(any(
	test,
	all(target_arch = "wasm32", feature = "native", not(feature = "web"))
)))]
async fn native_upload(
	_origin: &str,
	_url: &str,
	_token: &str,
	_size: u64,
) -> Result<(), &'static str> {
	Err(En.receipt_upload_unavailable())
}

/// The native picker's reply as the file door receives it. A file too large
/// for one reply keeps its exact size with no bytes, so the door can say how
/// large it is rather than guess.
#[cfg(any(
	test,
	all(
		target_arch = "wasm32",
		any(feature = "ios", feature = "android"),
		not(feature = "web")
	)
))]
#[cfg_attr(
	not(all(
		target_arch = "wasm32",
		any(feature = "ios", feature = "android"),
		not(feature = "web")
	)),
	allow(dead_code)
)]
pub(crate) async fn pick_file_for_intake()
-> Result<Option<crate::services::intake::Incoming>, &'static str> {
	use crate::services::intake::Incoming;
	use crate::services::intake::IncomingFile;

	Ok(match native::pick(MAX_RECEIPT_BYTES as u32).await? {
		None => None,
		Some(PickedFile::Bytes { name, mime, bytes }) => {
			Some(Incoming::File(IncomingFile {
				name,
				mime: Some(mime),
				size: bytes.len() as u64,
				bytes: Some(Arc::new(bytes)),
				staged: None,
				receipt_qr_codes: Default::default(),
			}))
		}
		Some(PickedFile::Staged(staged)) => {
			let size = staged.size;
			Some(Incoming::File(IncomingFile {
				name: staged.name.clone(),
				mime: Some(staged.mime.clone()),
				size,
				bytes: None,
				staged: Some(staged),
				receipt_qr_codes: Default::default(),
			}))
		}
		Some(PickedFile::TooLarge { name, mime, size }) => {
			Some(Incoming::File(IncomingFile {
				name,
				mime: Some(mime),
				size,
				bytes: None,
				staged: None,
				receipt_qr_codes: Default::default(),
			}))
		}
	})
}

#[cfg(test)]
pub(crate) fn test_staged(name: &str, mime: &str, bytes: Vec<u8>) -> SelectedFile {
	native::expect_upload(bytes.clone());
	native::expect_pick(encode_pick_reply(name, mime, &bytes));
	SelectedFile::from_staged(StagedFile {
		name: name.into(),
		mime: mime.into(),
		size: bytes.len() as u64,
		token: "test-staged-file".into(),
	})
	.expect("a valid staged receipt")
}

#[cfg(test)]
fn encode_pick_reply(name: &str, mime: &str, bytes: &[u8]) -> Vec<u8> {
	let mut reply = Vec::new();
	reply.extend_from_slice(&0u32.to_le_bytes());
	for text in [name, mime] {
		reply.extend_from_slice(&(text.len() as u32).to_le_bytes());
		reply.extend_from_slice(text.as_bytes());
	}
	reply.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
	reply.extend_from_slice(&0u32.to_le_bytes());
	reply.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
	reply.extend_from_slice(bytes);
	reply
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
	pub(crate) static TEST_PICKED: std::cell::RefCell<Option<Result<Option<SelectedFile>, &'static str>>> = const { std::cell::RefCell::new(None) };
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

		#[cfg(all(
			target_arch = "wasm32",
			feature = "native",
			any(feature = "ios", feature = "android"),
			not(feature = "web")
		))]
		return match source {
			Source::File => {
				native::pick(MAX_RECEIPT_BYTES as u32)
					.await?
					.map_or(Ok(None), PickedFile::into_selected)
			}
			Source::Camera => scanner::capture().await,
		};

		#[cfg(all(
			target_arch = "wasm32",
			feature = "native",
			not(any(feature = "ios", feature = "android")),
			not(feature = "web")
		))]
		return match source {
			Source::File => picked(leptoskit_plugin_document_picker::pick(picker_options()).await),
			Source::Camera => Err("This picker is unavailable here. Try another option."),
		};

		#[cfg(not(all(target_arch = "wasm32", any(feature = "web", feature = "native"))))]
		{
			let _ = source;
			Err("File selection is unavailable here.")
		}
	}
}

#[cfg(all(
	target_arch = "wasm32",
	any(
		feature = "web",
		all(feature = "native", not(any(feature = "ios", feature = "android")))
	)
))]
fn picker_options() -> leptoskit_plugin_document_picker::Options {
	leptoskit_plugin_document_picker::Options::new(leptoskit_plugin_document_picker::MAX_BYTES)
		.expect("the document picker's own limit is valid")
}

#[cfg(all(
	target_arch = "wasm32",
	any(
		feature = "web",
		all(feature = "native", not(any(feature = "ios", feature = "android")))
	)
))]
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
