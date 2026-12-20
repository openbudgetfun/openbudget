//! Light, dark, or the device's appearance, as the person chose it in
//! Settings, kept in the browser between visits.
//!
//! LeptosKit applies the choice; remembering it is the app's job. A browser
//! keeps it in local storage. Native hosts keep it with the other display options.

use leptoskit::appearance::Appearance;
use leptoskit::appearance::{self};

/// Applies the stored choice before the first render.
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(crate) fn restore() {
	if let Some(choice) = stored() {
		appearance::set(choice);
	}
}

/// Shows `choice` from now on and remembers it.
pub(crate) fn choose(choice: Appearance) {
	appearance::set(choice);
	store(choice);
	#[cfg(any(
		test,
		all(target_arch = "wasm32", feature = "native", not(feature = "web"))
	))]
	super::display::remember_theme(choice);
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
const KEY: &str = "openbudget.appearance";

/// The browser's local storage and one of its methods. Storage can be
/// missing or refused (a private window), which leaves the device's choice.
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(super) fn storage(method: &str) -> Option<(wasm_bindgen::JsValue, js_sys::Function)> {
	use wasm_bindgen::JsCast;

	let storage = js_sys::Reflect::get(&js_sys::global(), &"localStorage".into())
		.ok()
		.filter(|storage| storage.is_object())?;
	let method = js_sys::Reflect::get(&storage, &method.into())
		.ok()?
		.dyn_into::<js_sys::Function>()
		.ok()?;
	Some((storage, method))
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
fn stored() -> Option<Appearance> {
	let (storage, get) = storage("getItem")?;
	get.call1(&storage, &KEY.into())
		.ok()?
		.as_string()?
		.parse()
		.ok()
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
fn store(choice: Appearance) {
	if let Some((storage, set)) = storage("setItem") {
		let _ = set.call2(&storage, &KEY.into(), &choice.as_str().into());
	}
}

#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
fn store(_choice: Appearance) {}
