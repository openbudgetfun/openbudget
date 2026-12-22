//! A cookie that tells the server this browser may hold a saved sign-in.
//!
//! Sign-ins live in browser storage, which the server cannot read, so on its
//! own the server must answer every page with the "Opening OpenBudget…"
//! status the browser shows while it restores one. Over a slow connection
//! that status stays up until the whole client has downloaded. Without this
//! cookie, nobody is signed in here, so the server draws the sign-in pages
//! and the home page straight away, and the browser's first screen agrees.
//!
//! The cookie holds no credential, only `1`. A stale one costs the wait it
//! saves; a missing one, a returning visitor briefly seeing the home page.

/// The cookie's name.
#[cfg_attr(
	not(any(
		test,
		all(target_arch = "wasm32", feature = "web", not(feature = "extension")),
		all(not(target_arch = "wasm32"), feature = "ssr")
	)),
	allow(dead_code)
)]
pub(crate) const COOKIE: &str = "openbudget_signed_in";

/// How long the cookie lasts for a sign-in kept on this browser: the 400
/// days browsers allow. A sign-in kept only in this tab gets a cookie that
/// ends with the browser session instead.
#[cfg(any(test, all(target_arch = "wasm32", feature = "web", not(feature = "extension"))))]
const KEPT_SECONDS: u32 = 400 * 24 * 60 * 60;

/// Whether a `Cookie` header or `document.cookie` carries the hint.
#[cfg_attr(
	not(any(
		test,
		all(target_arch = "wasm32", feature = "web", not(feature = "extension")),
		all(not(target_arch = "wasm32"), feature = "ssr")
	)),
	allow(dead_code)
)]
pub(crate) fn holds(cookies: &str) -> bool {
	cookies
		.split(';')
		.filter_map(|pair| pair.trim().split_once('='))
		.any(|(name, value)| name == COOKIE && value == "1")
}

/// Whether the first screen should wait for a saved sign-in to be restored.
///
/// Native hosts and the extension have no server render to agree with, and
/// always wait. Tests choose with [`assume_present`].
pub(crate) fn present() -> bool {
	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	{
		document_cookies().is_none_or(|cookies| holds(&cookies))
	}
	#[cfg(all(not(target_arch = "wasm32"), feature = "ssr", not(test)))]
	{
		use leptoskit::server::axum::http::header::COOKIE as HEADER;
		use leptoskit::server::axum::http::request::Parts;

		leptoskit::reactive::use_context::<Parts>().is_none_or(|request| {
			request
				.headers
				.get_all(HEADER)
				.iter()
				.filter_map(|value| value.to_str().ok())
				.any(holds)
		})
	}
	#[cfg(test)]
	{
		ASSUME_PRESENT.get()
	}
	#[cfg(not(any(
		test,
		all(target_arch = "wasm32", feature = "web", not(feature = "extension")),
		all(not(target_arch = "wasm32"), feature = "ssr")
	)))]
	{
		true
	}
}

#[cfg(test)]
thread_local! {
	static ASSUME_PRESENT: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// What [`present`] answers in this test thread.
#[cfg(test)]
pub(crate) fn assume_present(present: bool) {
	ASSUME_PRESENT.set(present);
}

/// The `document.cookie` assignment that sets or clears the hint.
#[cfg(any(test, all(target_arch = "wasm32", feature = "web", not(feature = "extension"))))]
fn assignment(signed_in: bool, kept: bool, secure: bool) -> String {
	let lifetime = match (signed_in, kept) {
		(false, _) => "; Max-Age=0".to_owned(),
		(true, true) => format!("; Max-Age={KEPT_SECONDS}"),
		(true, false) => String::new(),
	};
	let secure = if secure { "; Secure" } else { "" };
	format!(
		"{COOKIE}={}; Path=/; SameSite=Lax{lifetime}{secure}",
		u8::from(signed_in)
	)
}

/// Records that this browser now holds a sign-in, kept across browser
/// restarts or only in this tab, or that it holds none.
#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
pub(super) fn record(signed_in: bool, kept: bool) {
	let Some(window) = web_sys::window() else {
		return;
	};
	let secure = window.location().protocol().is_ok_and(|scheme| scheme == "https:");
	if let Some(document) = window.document() {
		let _ = js_sys::Reflect::set(
			&document,
			&"cookie".into(),
			&assignment(signed_in, kept, secure).into(),
		);
	}
}

#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
fn document_cookies() -> Option<String> {
	let document = web_sys::window()?.document()?;
	js_sys::Reflect::get(&document, &"cookie".into())
		.ok()?
		.as_string()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn finds_the_hint_among_other_cookies() {
		assert!(holds("openbudget_signed_in=1"));
		assert!(holds("theme=dark; openbudget_signed_in=1; other=2"));
		assert!(!holds(""));
		assert!(!holds("openbudget_signed_in=0"));
		assert!(!holds("xopenbudget_signed_in=1; openbudget_signed_in_old=1"));
	}

	#[test]
	fn a_kept_sign_in_lasts_and_a_tab_sign_in_ends_with_the_browser() {
		assert_eq!(
			assignment(true, true, true),
			"openbudget_signed_in=1; Path=/; SameSite=Lax; Max-Age=34560000; Secure"
		);
		assert_eq!(
			assignment(true, false, false),
			"openbudget_signed_in=1; Path=/; SameSite=Lax"
		);
		assert_eq!(
			assignment(false, true, true),
			"openbudget_signed_in=0; Path=/; SameSite=Lax; Max-Age=0; Secure"
		);
	}
}
