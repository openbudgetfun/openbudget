//! The built client, served under a path that names its contents.
//!
//! Browsers keep such files for good and never ask about them again, which
//! saves a returning visitor a round trip for every file. A release changes
//! the path, so nobody runs an old client against a new page.

use std::fs;
use std::hash::DefaultHasher;
use std::hash::Hasher as _;
use std::io;
use std::path::Path;

use openbudget_kit_app::PageAssets;

use super::SiteConfig;

/// The client files on disk and where the pages find them.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Package {
	/// Names the contents of the files. `None` without a build, as in tests
	/// and `cargo run`; the plain paths serve then.
	pub(super) version: Option<String>,
	/// The URL directory of the client package, without slashes around it.
	pub(super) url_dir: String,
}

impl Package {
	pub(super) fn read(config: &SiteConfig) -> Self {
		let root = Path::new(&config.site_root);
		let version = version(&[&root.join(&config.site_pkg_dir), &root.join("assets")]).ok();
		let url_dir = version.as_ref().map_or_else(
			|| config.site_pkg_dir.clone(),
			|version| format!("{}/{version}", config.site_pkg_dir),
		);
		Self { version, url_dir }
	}

	/// What the page's head needs to link the same files.
	pub(super) fn page_assets(&self) -> PageAssets {
		PageAssets {
			version: self.version.clone(),
		}
	}
}

/// Hashes the names and contents of every file under `dirs`. The compressed
/// copies follow from the files beside them.
fn version(dirs: &[&Path]) -> io::Result<String> {
	let mut hasher = DefaultHasher::new();
	for dir in dirs {
		hash_files(dir, &mut hasher)?;
	}
	Ok(format!("{:016x}", hasher.finish()))
}

fn hash_files(dir: &Path, hasher: &mut DefaultHasher) -> io::Result<()> {
	let mut paths = fs::read_dir(dir)?
		.map(|entry| Ok(entry?.path()))
		.collect::<io::Result<Vec<_>>>()?;
	paths.sort();
	for path in paths {
		if path.extension().is_some_and(|kind| kind == "br" || kind == "gz") {
			continue;
		}
		hasher.write(path.file_name().unwrap_or_default().as_encoded_bytes());
		if path.is_dir() {
			hash_files(&path, hasher)?;
		} else {
			let contents = fs::read(&path)?;
			hasher.write_usize(contents.len());
			hasher.write(&contents);
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn site(app: &str) -> (std::path::PathBuf, SiteConfig) {
		let root = std::env::temp_dir().join(format!("openbudget-package-{}", uuid::Uuid::new_v4()));
		fs::create_dir_all(root.join("pkg")).unwrap();
		fs::create_dir_all(root.join("assets")).unwrap();
		fs::write(root.join("pkg/app.js"), app).unwrap();
		fs::write(root.join("assets/app.css"), "body{}").unwrap();
		let config = SiteConfig {
			site_root: root.to_str().unwrap().to_owned(),
			..SiteConfig::default()
		};
		(root, config)
	}

	#[test]
	fn the_path_names_the_contents_and_not_the_compressed_copies() {
		let (first, config) = site("one");
		let before = Package::read(&config);
		assert_eq!(before.url_dir, format!("pkg/{}", before.version.as_ref().unwrap()));
		fs::write(first.join("pkg/app.js.br"), "smaller").unwrap();
		assert_eq!(Package::read(&config), before);
		fs::write(first.join("pkg/app.js"), "two").unwrap();
		assert_ne!(Package::read(&config), before);

		let (second, same) = site("one");
		assert_eq!(Package::read(&same), before);
		fs::remove_dir_all(first).unwrap();
		fs::remove_dir_all(second).unwrap();
	}

	#[test]
	fn a_server_without_a_build_keeps_the_plain_paths() {
		let config = SiteConfig {
			site_root: "/nowhere".into(),
			..SiteConfig::default()
		};
		let package = Package::read(&config);
		assert_eq!((package.version, package.url_dir), (None, "pkg".into()));
	}
}
