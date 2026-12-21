//! Coming back to the app. There is no live channel from the server yet, so
//! a screen that is open while the person is away (in their bank's page, in
//! another app, in another tab) reads its data again when they come back.
//!
//! The browser says so through `document.visibilityState`; native hosts
//! through their lifecycle. A host that reports no lifecycle (the desktop
//! runners at this LeptosKit release) never counts a return, and screens
//! keep what they read.
//!
//! Only a return from the background counts: a notification shade or the
//! app switcher passing over the app does not send every screen's reads
//! again.

#[cfg(all(target_arch = "wasm32", any(feature = "web", feature = "native")))]
use std::cell::Cell;
use std::cell::RefCell;

use leptoskit::prelude::*;
use leptoskit::reactive::ArcRwSignal;

use crate::remember_keyed;

thread_local! {
	static RETURNS: RefCell<Option<ArcRwSignal<u64>>> = const { RefCell::new(None) };
	#[cfg(all(target_arch = "wasm32", any(feature = "web", feature = "native")))]
	static WATCHING: Cell<bool> = const { Cell::new(false) };
}

fn returns() -> ArcRwSignal<u64> {
	RETURNS.with_borrow_mut(|returns| returns.get_or_insert_with(|| ArcRwSignal::new(0)).clone())
}

/// How many times the person has come back to the app. Reading it inside a
/// screen builds the screen again after each return.
pub(crate) fn returns_seen() -> u64 {
	returns().get()
}

/// Whether the person came back since this screen (`key`) last asked. The
/// first call for a key answers `false`: a screen just opened has just read.
///
/// Call it while building the screen, and read again when it answers
/// `true`, keeping what is on screen until the new read arrives.
#[track_caller]
pub(crate) fn came_back<K: std::hash::Hash + ?Sized>(key: &K) -> bool {
	let now = returns_seen();
	let seen = remember_keyed(&(key, "foreground"), || now);
	if seen.get_untracked() == now {
		return false;
	}
	seen.set(now);
	true
}

/// Counts one return and builds the open screen again.
pub(crate) fn note_return() {
	returns().update(|count| *count = count.wrapping_add(1));
}

/// Starts following the app's lifecycle, once.
#[cfg(all(target_arch = "wasm32", any(feature = "web", feature = "native")))]
pub(crate) fn watch() {
	use leptoskit::lifecycle::AppState;
	use leptoskit::lifecycle::app_state;
	use leptoskit::lifecycle::app_state_change;

	if WATCHING.replace(true) {
		return;
	}
	crate::services::tasks::spawn(async move {
		// A host without a lifecycle answers Unavailable: nothing to follow.
		let Ok(mut last) = app_state().await else {
			return;
		};
		while let Ok(next) = app_state_change(last).await {
			let back = last == AppState::Background && next.is_visible();
			last = next;
			if back {
				note_return();
			}
		}
	});
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_screen_hears_each_return_once_and_not_on_its_first_build() {
		let owner = leptoskit::reactive::Owner::new();
		let state = owner.with(leptoskit::remember::ScreenState::new);
		let ask = || {
			owner.with(|| {
				state.provide();
				let mut answer = false;
				state.build(|| {
					answer = came_back("screen");
					leptoskit::prelude::View()
				});
				answer
			})
		};
		assert!(!ask());
		assert!(!ask());
		note_return();
		assert!(ask());
		assert!(!ask());
		note_return();
		note_return();
		assert!(ask());
		assert!(!ask());
	}
}
