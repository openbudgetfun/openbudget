//! Reads the product's release version from the workspace root, because this
//! crate's own version never changes and `openbudget --version` must name the
//! release it came from.

use std::error::Error;
use std::fs;

const ROOT_MANIFEST: &str = "../../Cargo.toml";

fn main() -> Result<(), Box<dyn Error>> {
	println!("cargo:rerun-if-changed=build.rs");
	println!("cargo:rerun-if-changed={ROOT_MANIFEST}");
	let manifest = fs::read_to_string(ROOT_MANIFEST)?;
	let version = manifest
		.split_once("[package]")
		.map(|(_, package)| package.split("\n[").next().unwrap_or(package))
		.and_then(|package| {
			package
				.lines()
				.find_map(|line| line.strip_prefix("version = \"")?.strip_suffix('"'))
		})
		.ok_or("the workspace root has no [package] version")?;
	println!("cargo:rustc-env=OPENBUDGET_RELEASE={version}");
	Ok(())
}
