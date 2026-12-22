//! Where a scan's pages come from on each platform.
//!
//! - iOS and Android open the system document camera (VisionKit's document
//!   camera, Google's ML Kit document scanner). It finds the page edges,
//!   straightens each page and lets the person add, retake and reorder pages
//!   before returning them all, each a JPEG at most 1600 pixels on its long
//!   side (the plugin's limit). A phone without it takes one photo instead.
//! - The web opens the camera for one page at a time, or the photo library
//!   for several, and redraws each photo upright as a JPEG no larger than
//!   [`WEB_LONG_SIDE`] pixels, so a scan of many pages stays one small PDF.
//! - A desktop app chooses one JPEG at a time.
//!
//! Every page is checked again by [`openbudget_scan::Page::new`].

use openbudget_messages::En;
use openbudget_messages::Messages;

/// Where to take pages from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
	/// The camera: a whole document on a phone, one page on the web.
	Camera,
	/// Existing photos, several at once where the platform allows.
	Photos,
}

/// The long side of a page redrawn in the browser, in pixels.
#[cfg_attr(
	not(all(target_arch = "wasm32", feature = "web")),
	allow(dead_code)
)]
pub(crate) const WEB_LONG_SIDE: u32 = 2000;

/// Why the camera gave no pages.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn camera_failed() -> &'static str {
	En.documents_camera_failed()
}

/// Why a chosen file cannot be a page.
pub(crate) fn not_a_photo() -> &'static str {
	En.documents_not_photo()
}

#[cfg(test)]
thread_local! {
	/// The pages the next capture returns in a screen test: JPEG bytes, or
	/// the message a failed capture shows. `Ok(vec![])` is a cancel.
	pub(crate) static TEST_PAGES: std::cell::RefCell<std::collections::VecDeque<Result<Vec<Vec<u8>>, &'static str>>> =
		const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
	/// Every source a screen test asked for, in order.
	pub(crate) static TEST_SOURCES: std::cell::RefCell<Vec<Source>> =
		const { std::cell::RefCell::new(Vec::new()) };
}

/// Whether this build can offer the camera at all.
pub(crate) fn has_camera() -> bool {
	cfg!(any(
		test,
		feature = "web",
		feature = "ios",
		feature = "android"
	))
}

/// Takes pages from `source`. An empty list means the person cancelled.
pub(crate) async fn pages(source: Source) -> Result<Vec<Vec<u8>>, &'static str> {
	#[cfg(test)]
	{
		TEST_SOURCES.with_borrow_mut(|sources| sources.push(source));
		return TEST_PAGES
			.with_borrow_mut(std::collections::VecDeque::pop_front)
			.unwrap_or(Ok(Vec::new()));
	}

	#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
	return web::pages(source).await;

	#[cfg(all(
		not(test),
		target_arch = "wasm32",
		any(feature = "ios", feature = "android"),
		not(feature = "web")
	))]
	return match source {
		Source::Camera => phone::document().await,
		Source::Photos => phone::picked_photo().await,
	};

	#[cfg(all(
		not(test),
		target_arch = "wasm32",
		feature = "native",
		not(any(feature = "ios", feature = "android")),
		not(feature = "web")
	))]
	return match source {
		Source::Camera => Err(camera_failed()),
		Source::Photos => desktop::one_photo().await,
	};

	#[cfg(all(
		not(test),
		not(all(target_arch = "wasm32", any(feature = "web", feature = "native")))
	))]
	{
		let _ = source;
		Err(camera_failed())
	}
}

/// The phone's document camera through the `receipt-camera` plugin.
///
/// Method 2 opens the document camera and replies with the page count;
/// method 3 replies with one page's JPEG by index, so no reply carries more
/// than one page; method 4 lets the plugin forget the pages.
#[cfg(all(
	not(test),
	target_arch = "wasm32",
	any(feature = "ios", feature = "android"),
	not(feature = "web")
))]
mod phone {
	use leptoskit_bridge::Error;
	use leptoskit_bridge::MethodId;
	use leptoskit_bridge::guest::Client;

	use super::camera_failed;

	const SCAN: u32 = 2;
	const PAGE: u32 = 3;
	const FORGET: u32 = 4;

	pub(super) async fn document() -> Result<Vec<Vec<u8>>, &'static str> {
		let client = Client::new("receipt-camera").map_err(|_| camera_failed())?;
		let reply = match client.call(MethodId(SCAN), &[]) {
			Ok(call) => call.await,
			Err(error) => Err(error),
		};
		let count = match reply {
			Ok(reply) if reply.len() == 1 => usize::from(reply[0]),
			Ok(_) => return Err(camera_failed()),
			Err(Error::Cancelled) => return Ok(Vec::new()),
			// No document camera on this phone: one ordinary photo.
			Err(Error::Unavailable) => return one_photo(&client).await,
			Err(_) => return Err(camera_failed()),
		};
		let mut pages = Vec::with_capacity(count);
		for index in 0..count {
			let page = match client.call(MethodId(PAGE), &[index as u8]) {
				Ok(call) => call.await,
				Err(error) => Err(error),
			};
			match page {
				Ok(jpeg) => pages.push(jpeg.to_vec()),
				Err(_) => {
					forget(&client).await;
					return Err(camera_failed());
				}
			}
		}
		forget(&client).await;
		Ok(pages)
	}

	async fn forget(client: &Client) {
		if let Ok(call) = client.call(MethodId(FORGET), &[]) {
			let _ = call.await;
		}
	}

	/// One photo from the phone's files, through the receipt picker.
	pub(super) async fn picked_photo() -> Result<Vec<Vec<u8>>, &'static str> {
		use crate::services::intake::Incoming;
		match crate::receipt_entry::pick_file_for_intake().await? {
			None => Ok(Vec::new()),
			Some(Incoming::File(file)) => {
				let bytes = file.bytes.ok_or_else(super::not_a_photo)?;
				Ok(vec![bytes.as_ref().clone()])
			}
			Some(_) => Err(super::not_a_photo()),
		}
	}

	async fn one_photo(client: &Client) -> Result<Vec<Vec<u8>>, &'static str> {
		match client.call(MethodId(0), &[]) {
			Ok(call) => match call.await {
				Ok(jpeg) => Ok(vec![jpeg.to_vec()]),
				Err(Error::Cancelled) => Ok(Vec::new()),
				Err(_) => Err(camera_failed()),
			},
			Err(_) => Err(camera_failed()),
		}
	}
}

/// One photo through the system file chooser.
#[cfg(all(
	not(test),
	target_arch = "wasm32",
	feature = "native",
	not(any(feature = "ios", feature = "android")),
	not(feature = "web")
))]
mod desktop {
	use leptoskit_bridge::Error;

	use super::not_a_photo;

	pub(super) async fn one_photo() -> Result<Vec<Vec<u8>>, &'static str> {
		let options =
			leptoskit_plugin_document_picker::Options::new(openbudget_scan::MAX_PAGE_BYTES as u32)
				.map_err(|_| not_a_photo())?;
		match leptoskit_plugin_document_picker::pick(options).await {
			Ok(document) => Ok(vec![document.bytes.to_vec()]),
			Err(Error::Cancelled) => Ok(Vec::new()),
			Err(_) => Err(not_a_photo()),
		}
	}
}

/// The browser's camera and photo library, and the canvas that redraws
/// each photo upright and smaller.
#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
mod web {
	use js_sys::Uint8Array;
	use wasm_bindgen::JsCast;
	use wasm_bindgen::JsValue;
	use wasm_bindgen::closure::Closure;
	use wasm_bindgen_futures::JsFuture;
	use web_sys::Blob;
	use web_sys::CanvasRenderingContext2d;
	use web_sys::Event;
	use web_sys::HtmlCanvasElement;
	use web_sys::HtmlInputElement;
	use web_sys::ImageBitmap;

	use super::Source;
	use super::WEB_LONG_SIDE;
	use super::camera_failed;
	use super::not_a_photo;

	/// JPEG quality for a redrawn page: sharp enough for small print.
	const QUALITY: f64 = 0.82;

	pub(super) async fn pages(source: Source) -> Result<Vec<Vec<u8>>, &'static str> {
		let files = choose(source).await?;
		let mut pages = Vec::with_capacity(files.len());
		for file in files {
			pages.push(redraw(&file).await.map_err(|_| not_a_photo())?);
		}
		Ok(pages)
	}

	/// Opens a hidden file input and waits for its files, or for a cancel.
	async fn choose(source: Source) -> Result<Vec<web_sys::File>, &'static str> {
		let document = web_sys::window()
			.and_then(|window| window.document())
			.ok_or_else(camera_failed)?;
		let input = document
			.create_element("input")
			.map_err(|_| camera_failed())?
			.dyn_into::<HtmlInputElement>()
			.map_err(|_| camera_failed())?;
		input.set_type("file");
		input.set_hidden(true);
		input.set_accept("image/jpeg,image/png,image/webp,image/heic,image/heif");
		match source {
			Source::Camera => {
				input
					.set_attribute("capture", "environment")
					.map_err(|_| camera_failed())?;
			}
			Source::Photos => input.set_multiple(true),
		}
		let (send, done) = futures::channel::oneshot::channel::<bool>();
		let send = std::rc::Rc::new(std::cell::RefCell::new(Some(send)));
		let changed = {
			let send = send.clone();
			Closure::<dyn FnMut(Event)>::new(move |_| {
				if let Some(send) = send.borrow_mut().take() {
					let _ = send.send(true);
				}
			})
		};
		let cancelled = Closure::<dyn FnMut(Event)>::new(move |_| {
			if let Some(send) = send.borrow_mut().take() {
				let _ = send.send(false);
			}
		});
		input.set_onchange(Some(changed.as_ref().unchecked_ref()));
		input
			.add_event_listener_with_callback("cancel", cancelled.as_ref().unchecked_ref())
			.map_err(|_| camera_failed())?;
		if let Some(body) = document.body() {
			let _ = body.append_child(&input);
		}
		input.click();
		let chosen = done.await.unwrap_or(false);
		input.remove();
		drop((changed, cancelled));
		if !chosen {
			return Ok(Vec::new());
		}
		let Some(list) = input.files() else {
			return Ok(Vec::new());
		};
		Ok((0..list.length())
			.filter_map(|index| list.get(index))
			.collect())
	}

	/// Draws a photo upright on a white canvas no larger than
	/// [`WEB_LONG_SIDE`], and returns it as a JPEG.
	async fn redraw(blob: &Blob) -> Result<Vec<u8>, JsValue> {
		let window = web_sys::window().ok_or(JsValue::NULL)?;
		// createImageBitmap applies the photo's EXIF orientation.
		let bitmap: ImageBitmap = JsFuture::from(window.create_image_bitmap_with_blob(blob)?)
			.await?
			.dyn_into()?;
		let (width, height) = (bitmap.width(), bitmap.height());
		if width == 0 || height == 0 {
			return Err(JsValue::NULL);
		}
		let scale = (f64::from(WEB_LONG_SIDE) / f64::from(width.max(height))).min(1.0);
		let target_width = ((f64::from(width) * scale).round() as u32).max(1);
		let target_height = ((f64::from(height) * scale).round() as u32).max(1);
		let canvas: HtmlCanvasElement = window
			.document()
			.ok_or(JsValue::NULL)?
			.create_element("canvas")?
			.dyn_into()?;
		canvas.set_width(target_width);
		canvas.set_height(target_height);
		let context: CanvasRenderingContext2d =
			canvas.get_context("2d")?.ok_or(JsValue::NULL)?.dyn_into()?;
		// A transparent PNG becomes a page on white paper, not black.
		context.set_fill_style_str("white");
		context.fill_rect(0.0, 0.0, target_width.into(), target_height.into());
		context.draw_image_with_image_bitmap_and_dw_and_dh(
			&bitmap,
			0.0,
			0.0,
			target_width.into(),
			target_height.into(),
		)?;
		bitmap.close();

		let (send, receive) = futures::channel::oneshot::channel::<JsValue>();
		let callback = Closure::once(move |blob: JsValue| {
			let _ = send.send(blob);
		});
		canvas.to_blob_with_type_and_encoder_options(
			callback.as_ref().unchecked_ref(),
			"image/jpeg",
			&JsValue::from_f64(QUALITY),
		)?;
		let jpeg: Blob = receive.await.map_err(|_| JsValue::NULL)?.dyn_into()?;
		let buffer = JsFuture::from(jpeg.array_buffer()).await?;
		Ok(Uint8Array::new(&buffer).to_vec())
	}
}

/// An address the page can show a captured photo at, on the web. It is
/// released when the last page holding it is dropped.
pub(crate) struct Preview(#[cfg_attr(not(feature = "web"), allow(dead_code))] pub(crate) String);

impl Preview {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	pub(crate) fn new(jpeg: &[u8]) -> Option<Self> {
		let parts = js_sys::Array::new();
		parts.push(&js_sys::Uint8Array::from(jpeg));
		let options = web_sys::BlobPropertyBag::new();
		options.set_type("image/jpeg");
		let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).ok()?;
		web_sys::Url::create_object_url_with_blob(&blob)
			.ok()
			.map(Self)
	}

	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	pub(crate) fn new(_jpeg: &[u8]) -> Option<Self> {
		None
	}
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
impl Drop for Preview {
	fn drop(&mut self) {
		let _ = web_sys::Url::revoke_object_url(&self.0);
	}
}
