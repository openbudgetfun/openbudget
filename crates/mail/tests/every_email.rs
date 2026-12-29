//! What must hold for every email, whoever it goes to.

use std::path::Path;

use openbudget_api::WEB_ORIGIN;
use openbudget_mail::samples;

/// Every value of `attribute` in `html`.
fn values<'a>(html: &'a str, attribute: &str) -> Vec<&'a str> {
	html.split(&format!(" {attribute}=\""))
		.skip(1)
		.map(|rest| rest.split('"').next().unwrap_or_default())
		.collect()
}

#[test]
fn stays_under_the_size_gmail_cuts_off() {
	for (name, message) in samples::all() {
		assert!(
			message.html.len() < 100 * 1024,
			"{name} is {} bytes",
			message.html.len()
		);
	}
}

/// Gmail ignores a `<style>` past 8,192 characters.
#[test]
fn keeps_each_style_block_short_enough_for_gmail() {
	for (name, message) in samples::all() {
		for block in message.html.split("<style type=\"text/css\">").skip(1) {
			let css = block.split("</style>").next().unwrap();
			assert!(css.len() < 8_192, "{name} has {} characters", css.len());
		}
	}
}

#[test]
fn loads_nothing_but_the_logos() {
	let ours = ["email-lockup.png", "email-lockup-night.png"]
		.map(|file| format!("{WEB_ORIGIN}/assets/{file}"));
	for (name, message) in samples::all() {
		for source in values(&message.html, "src") {
			assert!(
				ours.iter().any(|logo| logo == source)
					|| name.starts_with("invoice")
						&& source == "https://api.example/invoices/logo/abc",
				"{name} loads {source}"
			);
		}
		for loader in ["url(", "@import", "@font-face", "<link", "<script"] {
			assert!(!message.html.contains(loader), "{name} has {loader}");
		}
	}
}

#[test]
fn every_image_has_words_for_when_it_is_off() {
	for (name, message) in samples::all() {
		let images = message.html.matches("<img").count();
		let named = values(&message.html, "alt");
		assert_eq!(named.len(), images, "{name}");
		assert!(named.iter().all(|alt| !alt.trim().is_empty()), "{name}");
	}
}

#[test]
fn has_a_subject_a_preview_and_plain_text_that_stand_alone() {
	for (name, message) in samples::all() {
		assert!(!message.subject.contains(['\r', '\n']), "{name}");
		assert!(
			message.html.contains("(prefers-color-scheme: dark)"),
			"{name}"
		);
		assert!(
			message.html.contains("mso-hide:all"),
			"{name} has no preview"
		);
		assert!(!message.text.is_empty(), "{name}");
		assert!(!message.text.contains(['<', '>']) || name.starts_with("invoice"));
		assert!(!message.text.contains("openbudget.app"), "{name}");
		assert!(!message.html.contains("openbudget.app"), "{name}");
	}
}

#[test]
fn the_logos_are_small_and_twice_the_size_they_are_shown() {
	let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
	for file in ["email-lockup.png", "email-lockup-night.png"] {
		let bytes = std::fs::read(assets.join(file)).unwrap();
		assert!(bytes.len() < 20 * 1024, "{file} is {} bytes", bytes.len());
		// Width and height follow the PNG signature and `IHDR`.
		let side = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
		assert_eq!((side(16), side(20)), (368, 104), "{file}");
	}
}
