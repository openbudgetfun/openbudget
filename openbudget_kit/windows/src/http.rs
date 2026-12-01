//! Installs the app's HTTP policy on Win32 because the pinned registrant
//! only generates runtime plugin installation for Linux desktop hosts.

use std::sync::Arc;

use leptoskit::native::NativeBackend;
use leptoskit::wasm::WasmHost;
use leptoskit_bridge_ffi::app::PluginHost;

/// Installs and grants HTTP before the guest resolves its transport.
pub(crate) fn install<B: NativeBackend>(
	plugins: &mut PluginHost,
	host: &mut WasmHost<B>,
) -> Result<(), Box<dyn std::error::Error>> {
	let http = leptoskit_plugin_http::from_config(env!("OPENBUDGET_WINDOWS_HTTP_OPTIONS"))?;
	plugins.install_async(host, Arc::new(http))?;
	Ok(())
}
