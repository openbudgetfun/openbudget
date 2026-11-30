//! Starts a local task on the active application runtime.

pub fn spawn(task: impl std::future::Future<Output = ()> + 'static) {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	wasm_bindgen_futures::spawn_local(task);
	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	leptoskit::guest::spawn(task);
	#[cfg(not(target_arch = "wasm32"))]
	tokio::task::spawn_local(task);
}
