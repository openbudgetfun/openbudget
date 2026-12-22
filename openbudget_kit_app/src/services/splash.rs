//! Tells the phone apps when there is a screen under their launch animation.
//!
//! `ios/App.swift` and Android's `SplashOverlay.kt` cover the window from the
//! first frame and leave on this call, so nobody sees the app half drawn.
//! A host that never hears it leaves by itself after a few seconds.

use std::cell::Cell;

use leptoskit_bridge::MethodId;
use leptoskit_bridge::guest::Client;

thread_local! {
	static TOLD: Cell<bool> = const { Cell::new(false) };
}

/// Lets the launch animation go. Only the first call reaches the host.
pub(crate) fn finish() {
	if TOLD.replace(true) {
		return;
	}
	let Ok(call) = Client::new("splash").and_then(|client| client.call(MethodId(0), &[])) else {
		return;
	};
	super::tasks::spawn(async move {
		let _ = call.await;
	});
}
