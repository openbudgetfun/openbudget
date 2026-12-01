//! Embeds the Windows manifest and the shared native HTTP policy.

use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
	println!("cargo:rerun-if-changed=app.manifest");

	if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
		return Ok(());
	}

	let runner = Path::new(env!("CARGO_MANIFEST_DIR"));
	let root = runner.parent().ok_or("missing LeptosKit app directory")?;
	println!("cargo:rerun-if-changed=../leptoskit.toml");
	let config = leptoskit_config::LeptoskitConfig::load_from(root)?;
	let options = config
		.native
		.plugin_options
		.get("http")
		.ok_or("missing native.plugin-options.http")?;
	let options = serde_json::to_string(options)?;
	println!("cargo:rustc-env=OPENBUDGET_WINDOWS_HTTP_OPTIONS={options}");

	if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
		let manifest = runner.join("app.manifest");
		println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
		println!(
			"cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
			manifest.display()
		);
	}

	Ok(())
}
