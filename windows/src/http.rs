//! Installs the Windows runner's plugins explicitly. At this pin, runtime
//! plugin generation covers Linux desktop hosts only, so every plugin the
//! guest calls is installed here: http, web-auth, secure-store and store,
//! plus `linking` (invoice PDFs, evidence exports, legal pages and bank
//! linking open in the system browser), `document-picker` (CSV and receipt
//! files) and the `deep-link` queue for `openbudget:` links.
//!
//! LeptosKit's `web-browser` has no Windows implementation (it declares
//! itself unavailable on every desktop); the app opens links through
//! `linking` instead, as on macOS and Linux.

use std::sync::Arc;

use leptoskit::native::NativeBackend;
use leptoskit::wasm::WasmHost;
use leptoskit_bridge_ffi::app::PluginHost;

/// Installs the plugins before the guest resolves their grants. `window` is
/// the runner's top-level window, which parents the file dialog.
pub(crate) fn install<B: NativeBackend>(
	plugins: &mut PluginHost,
	host: &mut WasmHost<B>,
	window: isize,
) -> Result<(), Box<dyn std::error::Error>> {
	let http = leptoskit_plugin_http::from_config(env!("OPENBUDGET_WINDOWS_HTTP_OPTIONS"))?;
	plugins.install_async(host, Arc::new(http))?;
	plugins.install_worker(
		host,
		Box::new(leptoskit_plugin_web_auth::desktop::WebAuth::default()),
	)?;
	let store = leptoskit_plugin_secure_store::SecureStore::new("com.openbudget.app")?;
	plugins.install_worker(host, Box::new(store))?;
	if let Some(local_data) = std::env::var_os("LOCALAPPDATA") {
		let data = std::path::PathBuf::from(local_data).join("com.openbudget.app");
		std::fs::create_dir_all(&data)?;
		plugins.install_worker(host, Box::new(leptoskit_plugin_store::Store::new(data)))?;
	}
	// Opening may wait for the system's browser launcher: off the UI thread.
	plugins.install_worker(host, Box::new(leptoskit_plugin_linking::desktop::Linking))?;
	// The dialog stays open as long as the person takes: on a worker.
	if let Some(parent) = openbudget_desktop_host::protocol::Parent::new(window) {
		plugins.install_worker(
			host,
			Box::new(openbudget_desktop_host::picker::DocumentPicker::new(parent)),
		)?;
	}
	// The link Windows started this copy with, if it was started by one.
	let links = openbudget_desktop_host::links::from_args(std::env::args());
	plugins.install(host, Box::new(links))?;
	// Where the `openbudget` command that came with the app is, and a way to
	// copy the line that sets it up. Another program can hold the clipboard
	// for a moment, so copying is off the UI thread.
	plugins.install(
		host,
		Box::new(openbudget_desktop_host::terminal::Terminal::new()),
	)?;
	if let Ok(clipboard) = leptoskit_plugin_clipboard::Clipboard::new() {
		plugins.install_worker(host, Box::new(clipboard))?;
	}
	Ok(())
}

/// Claims `openbudget:` links for this program. A failure leaves such links
/// unclaimed; the app still runs. The reason is not printed: it can name the
/// user's profile path.
pub(crate) fn register_links() {
	if openbudget_desktop_host::protocol::register().is_err() {
		eprintln!("openbudget: could not register the openbudget: link scheme");
	}
}
