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

/// The iOS, Android, macOS, Windows and Linux targets share one font table.
/// Its family must match the name embedded in the bundled TrueType face.
#[test]
fn mobile_and_desktop_use_only_noto_regular_for_every_role() {
	let manifest = include_str!("../leptoskit.toml");
	for role in ["body", "display", "figures"] {
		let section = format!("[theme.fonts.{role}]");
		let (_, rest) = manifest
			.split_once(&section)
			.unwrap_or_else(|| panic!("missing {section}"));
		let table = rest.split("\n[").next().unwrap();
		assert!(table.contains(r#"family = "Skribble Noto""#), "{section}");
		assert!(
			table.contains(r#"faces = [{ file = "fonts/SkribbleNoto-Regular.ttf", weight = 400 }]"#),
			"{section}"
		);
	}
}

#[test]
fn web_roles_share_noto_without_a_substitute_bold_face() {
	let css = stylesheet();
	let root = css.split_once(":root {").unwrap().1.split_once('}').unwrap().0;
	for role in ["body", "display", "figures"] {
		let alias = format!("--{role}: ");
		let family = root.split_once(&alias).unwrap().1.split_once(';').unwrap().0;
		assert_eq!(family.split(',').next(), Some("\"Skribble Noto\""), "{role}");
		assert!(!family.contains("Playful"), "{role}");
	}

	assert!(css.contains("font-synthesis-weight: auto;"));
	let mut noto = BTreeSet::new();
	for rule in css.split("@font-face {").skip(1) {
		let face = rule.split_once('}').unwrap().0;
		if face.contains("SkribbleLinearPlayful") {
			assert!(face.contains(r#"font-family: "Skribble Linear Playful";"#));
			continue;
		}
		assert!(face.contains(r#"font-family: "Skribble Noto";"#));
		assert!(face.contains("font-weight: 400;"));
		assert!(face.contains(r#"url("fonts/SkribbleNoto-Regular.ttf")"#));
		let mut slices = urls(face, ".woff2").into_iter();
		let slice = slices.next().expect("missing WOFF2 slice");
		assert!(slices.next().is_none());
		assert!(slice.starts_with("../fonts/SkribbleNoto-Regular."));
		assert!(noto.insert(slice), "duplicate Noto slice");
	}
	assert!(noto.contains("../fonts/SkribbleNoto-Regular.latin.woff2"));
}
