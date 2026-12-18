//! Installs the Windows runner's HTTP and secure-store plugins explicitly.
//! At this pin, runtime plugin generation covers Linux desktop hosts.

use std::sync::Arc;

use leptoskit::native::NativeBackend;
use leptoskit::wasm::WasmHost;
use leptoskit_bridge_ffi::app::PluginHost;

/// Installs the plugins before the guest resolves their grants.
pub(crate) fn install<B: NativeBackend>(
	plugins: &mut PluginHost,
	host: &mut WasmHost<B>,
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
	Ok(())
}
