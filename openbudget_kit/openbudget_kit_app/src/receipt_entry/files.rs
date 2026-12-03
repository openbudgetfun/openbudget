use std::sync::Arc;

#[cfg(any(target_arch = "wasm32", test))]
use openbudget_serverpod_client::receipt::MAX_RECEIPT_BYTES;

#[derive(Clone)]
pub(super) struct SelectedFile {
	pub(super) name: String,
	pub(super) mime: &'static str,
	pub(super) bytes: Arc<Vec<u8>>,
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	preview: Option<Arc<browser::Preview>>,
}

#[cfg(any(target_arch = "wasm32", test))]
impl SelectedFile {
	pub(super) fn new(name: String, bytes: Vec<u8>) -> Result<Self, &'static str> {
		if bytes.len() > MAX_RECEIPT_BYTES {
			return Err("Choose a receipt up to 4 MB.");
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
			bytes: Arc::new(bytes),
		})
	}
}

impl SelectedFile {
	pub(super) fn preview(&self) -> Option<&str> {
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
		#[cfg(all(target_arch = "wasm32", feature = "web"))]
		return picked(match started {
			Ok(future) => future.await,
			Err(error) => Err(error),
		});

		#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
		return match source {
			Source::File => picked(leptoskit_plugin_document_picker::pick(picker_options()).await),
			Source::Camera => {
				use leptoskit_bridge::MethodId;
				use leptoskit_bridge::guest::Client;
				let capture = async {
					let reply = Client::new("receipt-camera")?
						.call(MethodId(0), &[])?
						.await?;
					Ok(leptoskit_plugin_document_picker::Document {
						name: "Receipt photo.jpg".into(),
						mime_type: Some("image/jpeg".into()),
						bytes: reply,
					})
				}
				.await;
				picked(capture)
			}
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
	use leptoskit_bridge::Error;
	match result {
		Ok(document) => SelectedFile::new(document.name, document.bytes.to_vec()).map(Some),
		Err(Error::Cancelled) => Ok(None),
		Err(Error::PermissionDenied) => {
			Err("Access was blocked. Check permissions or choose a file.")
		}
		Err(Error::TooLarge) => Err("Choose a receipt up to 4 MB."),
		Err(Error::Unavailable) => Err("This picker is unavailable here. Try another option."),
		Err(_) => Err("Could not open the receipt. Try again or choose a different file."),
	}
}

pub(crate) async fn open_download(url: &str) -> Result<(), ()> {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	return web_sys::window()
		.ok_or(())?
		.location()
		.assign(url)
		.map_err(|_| ());

	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	{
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

/// What a file dropped on the receipt page does with what was read from it.
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(super) type Deliver = std::sync::Arc<dyn Fn(Result<Option<SelectedFile>, &'static str>)>;

/// A receipt dropped from the computer onto the page, while `here` says the
/// page is still choosing a file: `active` is true while one is held over
/// the window, and `deliver` receives it as the picker would.
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(super) fn drop_target(
	active: leptoskit::prelude::RwSignal<bool>,
	here: std::sync::Arc<dyn Fn() -> bool>,
	deliver: Deliver,
) {
	drop_zone::register(drop_zone::Target {
		active,
		here,
		deliver,
	});
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod drop_zone {
	use std::cell::OnceCell;
	use std::cell::RefCell;
	use std::sync::Arc;

	use leptos::leptos_dom::helpers::WindowListenerHandle;
	use leptos::leptos_dom::helpers::window_event_listener_untyped;
	use leptoskit::prelude::*;
	use leptoskit_plugin_document_picker::web::read_file;
	use wasm_bindgen::JsCast;

	use super::Deliver;
	use super::picked;
	use super::picker_options;

	#[derive(Clone)]
	pub(super) struct Target {
		pub(super) active: RwSignal<bool>,
		pub(super) here: Arc<dyn Fn() -> bool>,
		pub(super) deliver: Deliver,
	}

	thread_local! {
		static CURRENT: RefCell<Option<Target>> = const { RefCell::new(None) };
		static LISTENERS: OnceCell<[WindowListenerHandle; 3]> = const { OnceCell::new() };
	}

	pub(super) fn register(target: Target) {
		CURRENT.replace(Some(target));
		// The listeners belong to the browser window, whose page can rebuild
		// while a file is over it.
		LISTENERS.with(|listeners| {
			listeners.get_or_init(|| {
				[
					window_event_listener_untyped("dragover", drag_over),
					window_event_listener_untyped("dragleave", |_| {
						if let Some(target) = CURRENT.with_borrow(Clone::clone) {
							let _ = target.active.try_set(false);
						}
					}),
					window_event_listener_untyped("drop", drop_file),
				]
			});
		});
	}

	fn current() -> Option<Target> {
		CURRENT
			.with_borrow(Clone::clone)
			.filter(|target| (target.here)())
	}

	fn drag_over(event: web_sys::Event) {
		let Some(drag) = event.dyn_ref::<web_sys::DragEvent>() else {
			return;
		};
		let Some(target) = current() else {
			return;
		};
		let has_files = drag.data_transfer().is_some_and(|data| {
			data.types()
				.iter()
				.any(|kind| kind.as_string().as_deref() == Some("Files"))
		});
		if has_files {
			event.prevent_default();
			if target.active.try_get_untracked() == Some(false) {
				target.active.set(true);
			}
		}
	}

	fn drop_file(event: web_sys::Event) {
		let Some(drag) = event.dyn_ref::<web_sys::DragEvent>() else {
			return;
		};
		let Some(target) = current() else {
			return;
		};
		let Some(file) = drag
			.data_transfer()
			.and_then(|data| data.files())
			.and_then(|files| files.get(0))
		else {
			return;
		};
		event.prevent_default();
		let _ = target.active.try_set(false);
		crate::services::tasks::spawn(async move {
			let result = picked(read_file(&file, picker_options()).await);
			if (target.here)() {
				(target.deliver)(result);
			}
		});
	}
}
