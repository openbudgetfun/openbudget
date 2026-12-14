//! Starts a local task on the active application runtime.

use std::future::Future;
use std::pin::Pin;

#[inline]
pub fn spawn(task: impl Future<Output = ()> + 'static) {
	spawn_boxed(Box::pin(task));
}

#[inline(never)]
fn spawn_boxed(task: Pin<Box<dyn Future<Output = ()> + 'static>>) {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	wasm_bindgen_futures::spawn_local(task);
	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	leptoskit::guest::spawn(task);
	#[cfg(not(target_arch = "wasm32"))]
	tokio::task::spawn_local(task);
}
