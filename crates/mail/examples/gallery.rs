//! Writes every email, with invented data, to one HTML page.
//!
//! ```sh
//! cargo run --locked -p openbudget-mail --example gallery [folder]
//! ```
//!
//! Each email is shown light and dark, on a phone and wide, with images off,
//! and as plain text. The page needs no network: the logos are copied beside
//! it from `assets/`, and nothing is ever sent.

use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use leptoskit_email::escape::escape_attr;
use leptoskit_email::escape::escape_html;
use openbudget_api::WEB_ORIGIN;
use openbudget_mail::Message;
use openbudget_mail::samples;

const LOGOS: [&str; 2] = ["email-lockup.png", "email-lockup-night.png"];
/// Stands in for a business's own logo, which the examples link to but no
/// server has.
const BUSINESS_LOGO: &str = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='150' height='44' viewBox='0 0 150 44'%3E%3Ccircle cx='22' cy='22' r='15' fill='%237c3aed'/%3E%3Ctext x='46' y='29' font-family='Georgia,serif' font-size='21' fill='%2316111f'%3EAcme Studio%3C/text%3E%3C/svg%3E";
const STYLE: &str = "body{margin:0;padding:24px;font:16px/1.5 system-ui,sans-serif;background:#d9d4e4;color:#1a1233}\
	section{margin:0 0 56px}h2{margin:0 0 4px}p{margin:0 0 12px}\
	.row{display:flex;gap:16px;overflow-x:auto;align-items:flex-start}\
	figure{margin:0;flex:none}iframe{border:0;display:block;background:#fff}\
	pre{width:390px;margin:0;padding:16px;box-sizing:border-box;background:#fff;white-space:pre-wrap;overflow-wrap:anywhere}";

fn main() -> Result<(), Box<dyn Error>> {
	let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
	let folder = std::env::args_os()
		.nth(1)
		.map_or_else(|| root.join("target/email-gallery"), PathBuf::from);
	fs::create_dir_all(&folder)?;
	for logo in LOGOS {
		fs::copy(root.join("assets").join(logo), folder.join(logo))?;
	}

	let mut page = format!(
		"<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>OpenBudget emails</title><style>{STYLE}</style><h1>OpenBudget emails</h1>"
	);
	for (name, message) in samples::all() {
		write_email(&mut page, name, &message)?;
	}
	// Frames cannot tell their own height to the page without a script.
	page.push_str("<script>for(const f of document.querySelectorAll('iframe'))f.onload=()=>{f.height=f.contentDocument.documentElement.scrollHeight};</script></html>");
	let index = folder.join("index.html");
	fs::write(&index, page)?;
	println!("{}", index.canonicalize()?.display());
	Ok(())
}

fn write_email(page: &mut String, name: &str, message: &Message) -> std::fmt::Result {
	let local = message
		.html
		.replace(&format!("{WEB_ORIGIN}/assets/"), "")
		.replace("https://api.example/invoices/logo/abc", BUSINESS_LOGO);
	// A frame follows the reader's own appearance, so the dark one has its
	// dark rules made unconditional and the light one has them removed.
	let dark = local.replace("(prefers-color-scheme: dark)", "all");
	let light = local.replace("(prefers-color-scheme: dark)", "not all");
	let blocked = light.replace(" src=\"", " data-src=\"");

	write!(
		page,
		"<section id=\"{name}\"><h2>{}</h2><p>{name}, {} KB</p><div class=\"row\">",
		escape_html(&message.subject),
		message.html.len().div_ceil(1024)
	)?;
	for (look, width, html) in [
		("light", 390, &light),
		("dark", 390, &dark),
		("images-off", 390, &blocked),
		("light", 640, &light),
		("dark", 640, &dark),
	] {
		write!(
			page,
			"<figure><figcaption>{look}, {width}</figcaption><iframe data-look=\"{look}\" title=\"{name}, {look}, {width}\" width=\"{width}\" srcdoc=\"{}\"></iframe></figure>",
			escape_attr(html)
		)?;
	}
	write!(
		page,
		"<figure><figcaption>plain text</figcaption><pre>{}</pre></figure></div></section>",
		escape_html(&message.text)
	)
}
