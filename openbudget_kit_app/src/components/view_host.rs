//! Hosts an AI app's view on the `/views/<id>` page, the way Claude,
//! ChatGPT, Gemini and Grok host it in a chat.
//!
//! The view is the MCP Apps widget the app's server serves at
//! `/api/views/v1/frame`, in a frame sandboxed to scripts only, so it can
//! reach neither this page nor the person's sign-in. This side speaks the
//! host half of the MCP Apps protocol over `postMessage`: it answers
//! `ui/initialize` with the theme, hands the widget the drawn view, draws it
//! again when the person moves a control, and sizes the frame to its
//! content. Asking the AI app a follow-up only works in the chat, so the
//! widget is told so.

use std::cell::RefCell;
use std::rc::Rc;

use leptoskit::appearance::Appearance;
use leptoskit_skribble::Tone;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;

use crate::services::reader;
use crate::services::session::Session;
use crate::theme::BRAND;
use crate::theme::INK;
use crate::theme::INK_2;
use crate::theme::INK_3;
use crate::theme::MIST;
use crate::theme::PAPER;

const FRAME_PATH: &str = "/api/views/v1/frame";
const PROTOCOL_VERSION: &str = "2026-01-26";
const MAX_FRAME_HEIGHT: f64 = 6000.0;

thread_local! {
	/// The page's message listener. A new view replaces it, so leaving and
	/// opening views never stacks listeners.
	static LISTENER: RefCell<Option<Closure<dyn FnMut(web_sys::MessageEvent)>>> =
		const { RefCell::new(None) };
}

/// Puts the widget for `view` into its place on the page, with `drawn`, the
/// first drawing, ready to hand over once it says hello.
pub(crate) fn mount(session: Session, view: Uuid, drawn: Value) {
	let Some(window) = web_sys::window() else {
		return;
	};
	place(window, session, view, drawn, 0);
}

/// Waits a few frames for the page to draw the frame's place.
fn place(window: web_sys::Window, session: Session, view: Uuid, drawn: Value, tries: u32) {
	let Some(document) = window.document() else {
		return;
	};
	let Some(slot) = document.get_element_by_id(&format!("openbudget-view-{view}")) else {
		if tries < 60 {
			let again = window.clone();
			let callback =
				Closure::once_into_js(move || place(again, session, view, drawn, tries + 1));
			let _ = window.request_animation_frame(callback.unchecked_ref());
		}
		return;
	};
	if slot.child_element_count() > 0 {
		return;
	}
	let Ok(frame) = document
		.create_element("iframe")
		.map(JsCast::unchecked_into::<web_sys::HtmlIFrameElement>)
	else {
		return;
	};
	frame.set_src(FRAME_PATH);
	frame.set_title("View");
	let _ = frame.set_attribute("sandbox", "allow-scripts");
	let _ = frame.set_attribute("referrerpolicy", "no-referrer");
	// The page's CSP allows no style attributes, so style through the CSSOM.
	let style = frame.style();
	for (name, value) in [
		("display", "block"),
		("width", "100%"),
		("border", "0"),
		("background", "transparent"),
	] {
		let _ = style.set_property(name, value);
	}
	let _ = frame.set_attribute("height", "480");
	if slot.append_child(&frame).is_err() {
		return;
	}
	listen(
		&window,
		Host {
			session,
			view,
			frame,
			first: Rc::new(RefCell::new(Some(drawn))),
		},
	);
}

#[derive(Clone)]
struct Host {
	session: Session,
	view: Uuid,
	frame: web_sys::HtmlIFrameElement,
	/// The first drawing, handed over once.
	first: Rc<RefCell<Option<Value>>>,
}

fn listen(window: &web_sys::Window, host: Host) {
	let handler =
		Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |event: web_sys::MessageEvent| {
			// Only this view's frame speaks to the page. The frame's window
			// has an opaque origin, so it is not an instance of this page's
			// `Window`: compare the objects themselves rather than cast.
			let Some(frame) = host.frame.content_window() else {
				return;
			};
			let from_frame = event.source().is_some_and(|source| {
				AsRef::<JsValue>::as_ref(&source) == AsRef::<JsValue>::as_ref(&frame)
			});
			if !from_frame {
				return;
			}
			let Some(message) = js_sys::JSON::stringify(&event.data())
				.ok()
				.and_then(|text| text.as_string())
				.and_then(|text| serde_json::from_str::<Value>(&text).ok())
			else {
				return;
			};
			answer(&host, &message);
		});
	LISTENER.with_borrow_mut(|listener| {
		if let Some(old) = listener.take() {
			let _ =
				window.remove_event_listener_with_callback("message", old.as_ref().unchecked_ref());
		}
		let _ =
			window.add_event_listener_with_callback("message", handler.as_ref().unchecked_ref());
		*listener = Some(handler);
	});
}

fn answer(host: &Host, message: &Value) {
	let id = message.get("id").cloned();
	let method = message
		.get("method")
		.and_then(Value::as_str)
		.unwrap_or_default();
	let params = message.get("params").cloned().unwrap_or(Value::Null);
	match (method, id) {
		("ui/initialize", Some(id)) => reply(host, id, Ok(initialized())),
		("ui/notifications/initialized", None) => {
			if let Some(first) = host.first.borrow_mut().take() {
				notify(
					host,
					"ui/notifications/tool-result",
					first["result"].clone(),
				);
			}
		}
		("ui/notifications/size-changed", None) => {
			if let Some(height) = params.get("height").and_then(Value::as_f64)
				&& height.is_finite()
				&& height > 0.0
			{
				let _ = host
					.frame
					.set_attribute("height", &height.min(MAX_FRAME_HEIGHT).ceil().to_string());
			}
		}
		("tools/call", Some(id)) => {
			let inputs = params
				.get("arguments")
				.and_then(|arguments| arguments.get("inputs"))
				.filter(|inputs| inputs.is_object())
				.cloned()
				.unwrap_or_else(|| json!({}));
			let host = host.clone();
			crate::services::tasks::spawn(async move {
				let drawn = reader::render_view(&host.session, host.view, inputs).await;
				let result = match drawn {
					Ok(drawn) => Ok(drawn["result"].clone()),
					Err(_) => Err((-32603, "The view could not be drawn again.")),
				};
				reply(&host, id, result);
			});
		}
		("ui/message", Some(id)) => reply(
			host,
			id,
			Ok(json!({
				"isError": true,
				"content": [{
					"type": "text",
					"text": "Ask this in the AI app the view came from.",
				}],
			})),
		),
		(_, Some(id)) => reply(host, id, Err((-32601, "Not available here."))),
		_ => {}
	}
}

/// The host's answer to `ui/initialize`: the theme, and the app's own
/// paper, ink and card colours so the view sits on the page like the rest
/// of it.
fn initialized() -> Value {
	let dark = dark();
	let pick = |tone: Tone| {
		if dark {
			tone.dark.css_hex()
		} else {
			tone.light.css_hex()
		}
	};
	json!({
		"protocolVersion": PROTOCOL_VERSION,
		"hostInfo": { "name": "OpenBudget", "version": env!("CARGO_PKG_VERSION") },
		"hostCapabilities": {
			"serverTools": {},
		},
		"hostContext": {
			"theme": if dark { "dark" } else { "light" },
			"styles": {
				"variables": {
					"--color-background-primary": pick(PAPER),
					"--color-text-primary": pick(INK),
					"--color-text-secondary": pick(INK_2),
					"--budget-focus": pick(crate::theme::BALLPOINT),
					"--accent": BRAND.light.css_hex(),
					"--accent-dark": BRAND.dark.css_hex(),
					"--on-accent": PAPER.light.css_hex(),
					"--on-accent-dark": PAPER.dark.css_hex(),
					"--surface": MIST.light.css_hex(),
					"--surface-dark": MIST.dark.css_hex(),
					"--muted": INK_3.light.css_hex(),
					"--muted-dark": INK_3.dark.css_hex(),
				},
			},
			"displayMode": "inline",
			"platform": "web",
		},
	})
}

/// Whether the page is dark: the person's choice, or the device's.
fn dark() -> bool {
	match leptoskit::appearance::get_untracked() {
		Appearance::Dark => true,
		Appearance::Light => false,
		_ => web_sys::window()
			.and_then(|window| {
				window
					.match_media("(prefers-color-scheme: dark)")
					.ok()
					.flatten()
			})
			.is_some_and(|query| query.matches()),
	}
}

fn reply(host: &Host, id: Value, result: Result<Value, (i64, &str)>) {
	let message = match result {
		Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
		Err((code, text)) => {
			json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": text } })
		}
	};
	post(host, &message);
}

fn notify(host: &Host, method: &str, params: Value) {
	post(
		host,
		&json!({ "jsonrpc": "2.0", "method": method, "params": params }),
	);
}

/// Sends `message` to the frame. Its sandbox gives it an opaque origin, so
/// the target cannot be named; only the frame's own window receives it.
fn post(host: &Host, message: &Value) {
	let Some(frame) = host.frame.content_window() else {
		return;
	};
	let Ok(value) = js_sys::JSON::parse(&message.to_string()) else {
		return;
	};
	let _ = frame.post_message(&value, "*");
}
