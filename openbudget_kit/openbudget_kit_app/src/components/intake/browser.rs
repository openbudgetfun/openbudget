//! The browser's ways through the file door: files dropped on the window,
//! a file or text pasted while no field has focus, and the file input.
//!
//! This is the only module that touches the browser's drag, drop and
//! clipboard events; a source test keeps it that way.

use std::cell::Cell;
use std::cell::OnceCell;
use std::cell::RefCell;
use std::sync::Arc;

use js_sys::Uint8Array;
use leptoskit::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::JsFuture;

use super::Drag;
use super::arrive;
use super::budget_here;
use super::reading;
use crate::routes::Navigation;
use crate::services::intake::Incoming;
use crate::services::intake::IncomingFile;
use crate::services::intake::READ_LIMIT;
use crate::services::session;
use crate::services::session::Session;
use crate::services::tasks;

thread_local! {
	/// The session and navigation from the last render. Window events run
	/// outside any reactive owner, where `session::current()` finds nothing.
	static PLACE: RefCell<Option<(Session, Navigation)>> = const { RefCell::new(None) };
	static LISTENERS: OnceCell<[Closure<dyn FnMut(web_sys::Event)>; 5]> = const { OnceCell::new() };
	/// How many elements the held files are over. Drag events fire as they
	/// cross each child, so the overlay follows this count, not each event,
	/// and does not flicker.
	static DEPTH: Cell<u32> = const { Cell::new(0) };
}

fn listen_window(
	name: &'static str,
	cb: impl FnMut(web_sys::Event) + 'static,
) -> Closure<dyn FnMut(web_sys::Event)> {
	let listener = Closure::<dyn FnMut(web_sys::Event)>::new(cb);
	if let Some(window) = web_sys::window() {
		let _ = window.add_event_listener_with_callback(name, listener.as_ref().unchecked_ref());
	}
	listener
}

/// Listens to the window for files, once; `navigation` is where they go.
/// Called on every render, inside the owner that provides the session.
pub(crate) fn install(navigation: &Navigation) {
	PLACE.replace(session::current().map(|session| (session, navigation.clone())));
	LISTENERS.with(|listeners| {
		listeners.get_or_init(|| {
			[
				listen_window("dragenter", drag_enter),
				listen_window("dragover", drag_over),
				listen_window("dragleave", drag_leave),
				listen_window("drop", drop_files),
				listen_window("paste", paste),
			]
		});
	});
}

fn context() -> Option<(Session, Navigation)> {
	PLACE.with_borrow(Clone::clone)
}

/// Whether a drag holds files. Dragged text, links and the app's own drags
/// are left alone.
fn carries_files(event: &web_sys::Event) -> Option<web_sys::DataTransfer> {
	let data = event.dyn_ref::<web_sys::DragEvent>()?.data_transfer()?;
	data.types()
		.iter()
		.any(|kind| kind.as_string().as_deref() == Some("Files"))
		.then_some(data)
}

fn hold() {
	if let Some((session, _)) = context()
		&& session.door.drag.with_untracked(|drag| *drag == Drag::Away)
	{
		session.door.set_drag(Drag::Over);
	}
}

fn drag_enter(event: web_sys::Event) {
	if carries_files(&event).is_none() {
		return;
	}
	event.prevent_default();
	DEPTH.set(DEPTH.get() + 1);
	hold();
}

fn drag_over(event: web_sys::Event) {
	let Some(data) = carries_files(&event) else {
		return;
	};
	// Taking the event is what lets the window accept a drop, and keeps the
	// browser from opening the file in place of the app. Outside a budget
	// the drop is refused, and the overlay says why.
	event.prevent_default();
	let accepting =
		context().is_some_and(|(session, navigation)| budget_here(&session, &navigation).is_some());
	data.set_drop_effect(if accepting { "copy" } else { "none" });
	if DEPTH.get() == 0 {
		DEPTH.set(1);
		hold();
	}
}

fn drag_leave(event: web_sys::Event) {
	if carries_files(&event).is_none() {
		return;
	}
	// Leaving the window ends the hold whatever the count says. Safari
	// names no related element for any leave, so the pointer decides.
	let outside = event
		.dyn_ref::<web_sys::MouseEvent>()
		.zip(web_sys::window())
		.is_some_and(|(pointer, window)| {
			let width = window
				.inner_width()
				.ok()
				.and_then(|width| width.as_f64())
				.unwrap_or(f64::MAX);
			let height = window
				.inner_height()
				.ok()
				.and_then(|height| height.as_f64())
				.unwrap_or(f64::MAX);
			let (x, y) = (f64::from(pointer.client_x()), f64::from(pointer.client_y()));
			x <= 0.0 || y <= 0.0 || x >= width || y >= height
		});
	let depth = if outside {
		0
	} else {
		DEPTH.get().saturating_sub(1)
	};
	DEPTH.set(depth);
	if depth == 0
		&& let Some((session, _)) = context()
		&& session.door.drag.with_untracked(|drag| *drag == Drag::Over)
	{
		session.door.set_drag(Drag::Away);
	}
}

fn drop_files(event: web_sys::Event) {
	let Some(data) = carries_files(&event) else {
		return;
	};
	event.prevent_default();
	DEPTH.set(0);
	let Some((session, navigation)) = context() else {
		return;
	};
	let files = data.files();
	let Some(file) = files.as_ref().and_then(|files| files.get(0)) else {
		session.door.set_drag(Drag::Away);
		return;
	};
	if budget_here(&session, &navigation).is_none() {
		session.door.set_drag(Drag::Away);
		return;
	}
	// The door takes one file at a time and says how many it left out.
	let left_out = files.map_or(0, |files| files.length().saturating_sub(1) as usize);
	reading(&session, &file.name());
	tasks::spawn(async move {
		let incoming = read(&file).await;
		arrive(&session, &navigation, incoming, left_out, None);
	});
}

/// Whether a field has focus, where a paste belongs to the field.
fn typing() -> bool {
	let Some(active) = web_sys::window()
		.and_then(|window| window.document())
		.and_then(|document| document.active_element())
	else {
		return false;
	};
	matches!(
		active.tag_name().to_ascii_lowercase().as_str(),
		"input" | "textarea" | "select"
	) || active
		.dyn_ref::<web_sys::HtmlElement>()
		.is_some_and(web_sys::HtmlElement::is_content_editable)
}

fn paste(event: web_sys::Event) {
	if typing() {
		return;
	}
	let Some(data) = event
		.dyn_ref::<web_sys::ClipboardEvent>()
		.and_then(web_sys::ClipboardEvent::clipboard_data)
	else {
		return;
	};
	let Some((session, navigation)) = context() else {
		return;
	};
	if budget_here(&session, &navigation).is_none() {
		return;
	}
	let files = data.files();
	if let Some(file) = files.as_ref().and_then(|files| files.get(0)) {
		event.prevent_default();
		let left_out = files.map_or(0, |files| files.length().saturating_sub(1) as usize);
		tasks::spawn(async move {
			let incoming = read(&file).await;
			arrive(&session, &navigation, incoming, left_out, None);
		});
		return;
	}
	if let Ok(text) = data.get_data("text/plain")
		&& !text.trim().is_empty()
	{
		event.prevent_default();
		arrive(&session, &navigation, Incoming::Text(text), 0, None);
	}
}

/// Reads a file the browser handed over. One larger than the door reads
/// keeps its name, type and size, which still say what it is.
async fn read(file: &web_sys::File) -> Incoming {
	let size = file.size();
	let size = if size.is_finite() && size >= 0.0 {
		size as u64
	} else {
		0
	};
	let mime = file.type_();
	let bytes = if size <= READ_LIMIT {
		read_file(file).await.ok().map(Arc::new)
	} else {
		None
	};
	Incoming::File(IncomingFile {
		name: file.name(),
		mime: (!mime.is_empty()).then_some(mime),
		size,
		bytes,
		staged: None,
		receipt_qr_codes: Default::default(),
	})
}

/// Reads a chosen browser File into a bounded guest buffer. The browser
/// path has no bridge, so a receipt up to the server's 12 MB limit can be
/// sent directly; the old plugin's 4 MB option was the only ceiling here.
async fn read_file(file: &web_sys::File) -> Result<Vec<u8>, ()> {
	let buffer = JsFuture::from(file.array_buffer()).await.map_err(|_| ())?;
	let bytes = Uint8Array::new(&buffer).to_vec();
	if bytes.len() as u64 > READ_LIMIT {
		return Err(());
	}
	Ok(bytes)
}

/// Opens the browser's file chooser for any kind of file: the door, not
/// the chooser, says what it is. The chooser opens before this returns,
/// while the press that asked for it still counts as the person's.
pub(super) fn pick_file() -> impl Future<Output = Result<Option<Incoming>, &'static str>> {
	let started = open();
	async move {
		let chosen = match started {
			Ok(chosen) => chosen.await,
			Err(message) => return Err(message),
		};
		match chosen {
			Some(file) => Ok(Some(read(&file).await)),
			None => Ok(None),
		}
	}
}

const UNAVAILABLE: &str = "Choosing a file is unavailable here.";

fn open() -> Result<impl Future<Output = Option<web_sys::File>>, &'static str> {
	let document = web_sys::window()
		.and_then(|window| window.document())
		.ok_or(UNAVAILABLE)?;
	let input = document
		.create_element("input")
		.ok()
		.and_then(|element| element.dyn_into::<web_sys::HtmlInputElement>().ok())
		.ok_or(UNAVAILABLE)?;
	input.set_type("file");
	input.set_hidden(true);
	let (send_change, change) = futures::channel::oneshot::channel();
	let on_change = Closure::once(move |_: web_sys::Event| {
		let _ = send_change.send(());
	});
	input.set_onchange(Some(on_change.as_ref().unchecked_ref()));
	let (send_cancel, cancel) = futures::channel::oneshot::channel();
	let on_cancel = Closure::once(move |_: web_sys::Event| {
		let _ = send_cancel.send(());
	});
	input
		.add_event_listener_with_callback("cancel", on_cancel.as_ref().unchecked_ref())
		.map_err(|_| UNAVAILABLE)?;
	document
		.body()
		.ok_or(UNAVAILABLE)?
		.append_child(&input)
		.map_err(|_| UNAVAILABLE)?;
	let guard = RemoveInput(input.clone());
	if js_sys::Reflect::get(input.as_ref(), &"showPicker".into())
		.is_ok_and(|method| method.is_function())
	{
		input
			.show_picker()
			.map_err(|_| "Access was blocked. Check permissions or choose a file.")?;
	} else {
		input.click();
	}
	Ok(async move {
		let _kept = (guard, on_change, on_cancel);
		if !matches!(
			futures::future::select(change, cancel).await,
			futures::future::Either::Left((Ok(()), _))
		) {
			return None;
		}
		input.files().and_then(|files| files.get(0))
	})
}

struct RemoveInput(web_sys::HtmlInputElement);

impl Drop for RemoveInput {
	fn drop(&mut self) {
		self.0.set_onchange(None);
		self.0.remove();
	}
}

/// Whether the browser says it has no network, which tells a lookup that
/// could not reach the server apart from one the server would not answer.
pub(crate) fn offline() -> bool {
	web_sys::window().is_some_and(|window| !window.navigator().on_line())
}

/// Puts `text` on the clipboard. The browser asks nothing for a write made
/// from a press, and a refusal leaves the clipboard as it was.
pub(crate) fn copy_text(text: &str) {
	if let Some(window) = web_sys::window() {
		let _ = window.navigator().clipboard().write_text(text);
	}
}
