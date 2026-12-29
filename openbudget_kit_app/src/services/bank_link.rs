//! What every screen that links a bank shares: keeping the opaque
//! continuation the server gave until the person comes back, and opening
//! the page where they choose their accounts.
//!
//! That page is outside the app. On the web it replaces this one, so the
//! continuation waits in this tab's session storage; a native browser can
//! outlive the screen that opened it, so there it waits in the session,
//! which forgets it on sign-out. It is never put in an address.
use crate::services::session::Session;

/// This tab's session storage, where the web keeps what must survive the
/// trip to the bank's page and back.
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(crate) fn storage() -> Option<web_sys::Storage> {
	web_sys::window()?.session_storage().ok().flatten()
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
fn key(entity: &str) -> String {
	format!("bank-link-{entity}")
}

// A native browser can outlive the sheet that launched it. Keep pending
// continuations scoped to the session and clear them on sign-out.
#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
#[derive(Clone, Default)]
struct Pending(std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>);

#[cfg(all(
	any(test, phone_rollout),
	not(all(target_arch = "wasm32", feature = "web"))
))]
pub(crate) fn has_continuation(session: &Session) -> bool {
	session
		.slot::<Pending>()
		.0
		.lock()
		.map_or(true, |tickets| !tickets.is_empty())
}

#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
impl crate::services::session::SessionSlot for Pending {
	fn on_sign_out(&self) {
		if let Ok(mut tickets) = self.0.lock() {
			tickets.clear();
		}
	}
}

/// The continuation of a link started for `entity` and not yet finished.
pub(crate) fn continuation(_session: &Session, entity: &str) -> Option<String> {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	return storage()?.get_item(&key(entity)).ok().flatten();
	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	{
		_session
			.slot::<Pending>()
			.0
			.lock()
			.ok()?
			.get(entity)
			.cloned()
	}
}

/// Keeps `token` as the continuation for `entity`, or forgets it for
/// `None`. False when it could not be kept.
pub(crate) fn persist(_session: &Session, entity: &str, token: Option<&str>) -> bool {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	{
		let Some(store) = storage() else { return false };
		let key = key(entity);
		match token {
			Some(t) => store.set_item(&key, t),
			None => store.remove_item(&key),
		}
		.is_ok()
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	{
		let pending = _session.slot::<Pending>();
		let Ok(mut tickets) = pending.0.lock() else {
			return false;
		};
		if let Some(value) = token {
			tickets.insert(entity.into(), value.into());
		} else {
			tickets.remove(entity);
		}
		true
	}
}

/// Opens the page where the person links their bank.
// Use the system browser for regular Hosted Link. Mobile embedded Link
// requires separately registered Universal Links / Android App Links.
#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
pub(crate) async fn open_page(url: &str) -> Result<(), ()> {
	use leptoskit_plugin_linking::Link;
	use leptoskit_plugin_linking::guest::Linking;
	let link = Link::parse(url).map_err(|_| ())?;
	Linking::new()
		.map_err(|_| ())?
		.open(&link)
		.await
		.map_err(|_| ())
}

#[cfg(not(all(target_arch = "wasm32", feature = "native", not(feature = "web"))))]
pub(crate) use crate::receipt_entry::open_link as open_page;
