//! Validate the full manifest at build time. The server only needs the
//! three public identifiers used by LeptosKit's native association routes.

use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
	println!("cargo::rerun-if-changed=../leptoskit.toml");
	let native = leptoskit_config::LeptoskitConfig::load_from(Path::new(".."))?.native;
	let out = std::env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?;
	std::fs::write(
		Path::new(&out).join("associations.rs"),
		format!(
			"({:?}, {:?}, &{:?})",
			native.package_id, native.apple_team_id, native.android_certificates,
		),
	)?;
	Ok(())
}
