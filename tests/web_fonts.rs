//! The typefaces stay small: `tools/fonts.py` writes the compact TrueType
//! files the native hosts read and the WOFF2 slices `assets/app.css` gives
//! browsers. These tests catch a face replaced without running it.

use std::collections::BTreeSet;
use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn stylesheet() -> String {
	std::fs::read_to_string(Path::new(ROOT).join("assets/app.css")).unwrap()
}

/// Every `url("…")` in the stylesheet that ends in `suffix`.
fn urls(css: &str, suffix: &str) -> Vec<String> {
	css.split("url(\"")
		.skip(1)
		.filter_map(|rest| rest.split_once("\")").map(|(url, _)| url.to_owned()))
		.filter(|url| url.ends_with(suffix))
		.collect()
}

fn size(path: &Path) -> u64 {
	std::fs::metadata(path)
		.unwrap_or_else(|error| panic!("{}: {error}", path.display()))
		.len()
}

#[test]
fn every_web_slice_is_declared_and_every_declared_slice_exists() {
	let css = stylesheet();
	let declared: BTreeSet<String> = urls(&css, ".woff2")
		.into_iter()
		.map(|url| url.strip_prefix("../fonts/").unwrap().to_owned())
		.collect();
	assert!(!declared.is_empty(), "app.css declares no WOFF2 slices");
	let shipped: BTreeSet<String> = std::fs::read_dir(Path::new(ROOT).join("public/fonts"))
		.unwrap()
		.map(|entry| entry.unwrap().file_name().into_string().unwrap())
		.collect();
	assert_eq!(declared, shipped, "run python3 tools/fonts.py");
	for ttf in urls(&css, ".ttf") {
		size(&Path::new(ROOT).join("assets").join(ttf));
	}
}

#[test]
fn english_pages_download_only_the_latin_slices() {
	let css = stylesheet();
	let latin: BTreeSet<String> = urls(&css, ".latin.woff2").into_iter().collect();
	let bytes: u64 = latin
		.iter()
		.map(|url| url.strip_prefix("../fonts/").unwrap())
		.map(|file| size(&Path::new(ROOT).join("public/fonts").join(file)))
		.sum();
	// Noto and both Linear Playful weights are about 121 KiB. The whole
	// TrueType files browsers downloaded before were 1.29 MiB.
	assert!(bytes < 150 * 1024, "the latin slices are {bytes} bytes");
}

#[test]
fn the_native_faces_stay_compact() {
	let bytes: u64 = std::fs::read_dir(Path::new(ROOT).join("assets/fonts"))
		.unwrap()
		.map(|entry| entry.unwrap().path())
		.filter(|path| path.extension().is_some_and(|extension| extension == "ttf"))
		.map(|path| size(&path))
		.sum();
	// Noto is 855 KiB and each Linear Playful face 138 KiB once compacted;
	// as Skribble releases them they total 1.29 MiB.
	assert!(
		bytes < 1200 * 1024,
		"the TrueType faces are {bytes} bytes; run python3 tools/fonts.py"
	);
}
