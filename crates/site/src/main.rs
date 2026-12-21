//! Render openbudget.app as static HTML with LeptosKit.
mod desk;
mod home;
mod legal;

use chrono::{Datelike, Utc};
use leptoskit_web::{html, html::*, render_to_string};
use serde_json::json;
use std::{fs, io, path::Path};

const SITE: &str = "https://openbudget.app";
const APP: &str = "https://app.openbudget.app";
const SOURCE: &str = "https://github.com/openbudgetfun/openbudget";
const IMAGE_ALT: &str = "The OpenBudget mark, three paper envelopes filled with blue pencil and the tallest sealed with yellow wax, beside the words \"Put every dollar in an envelope.\"";

struct Page {
	path: &'static str,
	title: String,
	description: &'static str,
	content: HtmlElement,
}

fn pages() -> [Page; 6] {
	[
		home::page(),
		legal::privacy(),
		legal::terms(),
		legal::support(),
		legal::delete_account(),
		not_found(),
	]
}

fn not_found() -> Page {
	Page {
		path: "/404.html",
		title: "Nothing in this envelope | OpenBudget".into(),
		description: "This page does not exist. Head back to OpenBudget.",
		content: html::main()
			.id("main")
			.class("not-found")
			.child(
				div()
					.class("not-found-art")
					.child(RawHtml::trusted(include_str!("../art/source.svg"))),
			)
			.child(
				h1().class("not-found-title")
					.text("Nothing in this envelope."),
			)
			.child(
				p().class("lede")
					.text("The page you were after does not exist, or it has moved."),
			)
			.child(
				div()
					.class("cta-row")
					.child(
						a().class("button button-ink")
							.attr("href", "/")
							.text("Back to OpenBudget"),
					)
					.child(
						a().class("button button-paper")
							.attr("href", APP)
							.text("Open the web app"),
					),
			),
	}
}

fn json_script(kind: &str, data: serde_json::Value) -> HtmlElement {
	script()
		.attr("type", kind)
		.raw_html(RawHtml::trusted(escape_json_for_script(&data.to_string())))
}

fn metadata(page: &Page) -> HtmlElement {
	let url = format!("{SITE}{}", page.path);
	let image = format!("{SITE}/og.png");
	let mut tags = head()
		.child(meta().attr("charset", "utf-8"))
		.child(title().text(&page.title))
		.child(script().raw_html(RawHtml::trusted(
			"document.documentElement.classList.add('js')",
		)))
		.children(
			[
				("viewport", "width=device-width, initial-scale=1.0"),
				("description", page.description),
				("color-scheme", "light dark"),
				("twitter:card", "summary_large_image"),
				("twitter:title", &page.title),
				("twitter:description", page.description),
				("twitter:image", &image),
				("twitter:image:alt", IMAGE_ALT),
			]
			.map(|(name, value)| meta().attr("name", name).attr("content", value)),
		)
		.children(
			[
				("og:type", "website"),
				("og:site_name", "OpenBudget"),
				("og:title", &page.title),
				("og:description", page.description),
				("og:url", &url),
				("og:image", &image),
				("og:image:width", "1200"),
				("og:image:height", "630"),
				("og:image:alt", IMAGE_ALT),
			]
			.map(|(name, value)| meta().attr("property", name).attr("content", value)),
		)
		.children(
			[("light", "#FCF8EF"), ("dark", "#1D2131")].map(|(scheme, color)| {
				meta()
					.attr("name", "theme-color")
					.attr("media", format!("(prefers-color-scheme: {scheme})"))
					.attr("content", color)
			}),
		)
		.child(
			link()
				.attr("rel", "icon")
				.attr("href", "/favicon.svg")
				.attr("type", "image/svg+xml"),
		)
		.child(
			link()
				.attr("rel", "apple-touch-icon")
				.attr("href", "/apple-touch-icon.png"),
		)
		.children(
			[
				"skribble-gentle-extrabold",
				"skribble-linear-gentle-regular",
			]
			.map(|font| {
				link()
					.attr("rel", "preload")
					.attr("href", format!("/fonts/{font}.woff2"))
					.attr("as", "font")
					.attr("type", "font/woff2")
					.attr("crossorigin", "")
			}),
		)
		.child(link().attr("rel", "stylesheet").attr("href", "/styles.css"));
	if page.path == "/404.html" {
		return tags.child(meta().attr("name", "robots").attr("content", "noindex"));
	}
	tags = tags.child(link().attr("rel", "canonical").attr("href", &url));
	if page.path == "/" {
		tags = tags
			.child(script().attr("src", "/site.js").bool_attr("defer", true))
			.child(json_script(
				"application/ld+json",
				json!({
					"@context":"https://schema.org","@type":"SoftwareApplication",
					"name":"OpenBudget","applicationCategory":"FinanceApplication","operatingSystem":"Web",
					"url":url, "description":page.description,
					"offers":[{"@type":"Offer","name":"Free","price":"0","priceCurrency":"USD"},
						{"@type":"Offer","name":"OpenBudget Plus","price":"20","priceCurrency":"USD"}]
				}),
			));
	}
	tags
}

fn lockup(svg: &str, class: &str) -> RawHtml {
	RawHtml::trusted(svg.replace("<title>OpenBudget</title>", "").replacen(
		"<svg ",
		&format!(r#"<svg class="{class}" aria-hidden="true" focusable="false" "#),
		1,
	))
}

// Simple Icons GitHub glyph (CC0), redrawn by Skribble.
fn github(text: &str) -> HtmlElement {
	a().attr("href", SOURCE)
		.child(RawHtml::trusted(include_str!("../art/github-mark.svg")))
		.text(text)
}

fn masthead(home: bool) -> HtmlElement {
	let mut links = nav().class("masthead-nav").attr("aria-label", "Main");
	if home {
		links = links
			.child(a().attr("href", "/#different").text("Why it’s different"))
			.child(a().attr("href", "/#pricing").text("Pricing"))
			.child(a().attr("href", "/#questions").text("Questions"));
	}
	header()
		.class("masthead")
		.child(
			a().class("skip-link")
				.attr("href", "#main")
				.text("Skip to content"),
		)
		.child(
			a().class("masthead-brand")
				.attr("href", "/")
				.attr("aria-label", "OpenBudget home")
				.child(lockup(
					include_str!("../../../brand/lockup.svg"),
					"lockup brand-art brand-day",
				))
				.child(lockup(
					include_str!("../../../brand/lockup-night.svg"),
					"lockup brand-art brand-night",
				)),
		)
		.child(links.child(github("GitHub").class("with-mark")))
		.child(
			a().class("button button-ink button-small masthead-cta")
				.attr("href", APP)
				.text("Open the web app"),
		)
}

fn site_footer() -> HtmlElement {
	let year = Utc::now().year();
	let notice = format!(
		"© {year} OpenBudget. Tax reports and the assistant are guidance, not regulated financial or tax advice."
	);
	let links = [
		("/#pricing", "Pricing"),
		("/#questions", "Questions"),
		("/support", "Support"),
		("/privacy", "Privacy"),
		("/terms", "Terms"),
	];
	footer()
		.class("site-footer")
		.child(
			div()
				.class("footer-brand")
				.child(lockup(
					include_str!("../../../brand/lockup-mono.svg"),
					"lockup",
				))
				.child(p().text("Envelope budgeting across currencies.")),
		)
		.child(
			nav()
				.class("footer-nav")
				.attr("aria-label", "Footer")
				.child(a().attr("href", APP).text("Open the web app"))
				.child(github("Source on GitHub").class("with-mark"))
				.children(links.map(|(path, label)| a().attr("href", path).text(label))),
		)
		.child(p().class("footer-small").text(notice))
}

fn render(page: Page) -> String {
	let document = render_to_string(|| {
		html()
			.attr("lang", "en")
			.child(metadata(&page))
			.child(
				body()
					.child(masthead(page.path == "/"))
					.child(page.content)
					.child(site_footer()),
			)
			.into()
	});
	format!("<!DOCTYPE html>{document}")
}

fn copy_assets(from: &Path, to: &Path) -> io::Result<()> {
	fs::create_dir_all(to)?;
	for entry in fs::read_dir(from)? {
		let file = entry?;
		let dest = to.join(file.file_name());
		if file.file_type()?.is_dir() {
			copy_assets(&file.path(), &dest)?;
		} else if file.file_type()?.is_file() {
			fs::copy(file.path(), dest)?;
		}
	}
	Ok(())
}

fn build(out: &Path) -> io::Result<()> {
	let source = Path::new(env!("CARGO_MANIFEST_DIR"));
	copy_assets(&source.join("public"), out)?;
	fs::copy(
		source.join("../../brand/mark-small.svg"),
		out.join("favicon.svg"),
	)?;
	let mut sitemap = String::from(
		r#"<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">"#,
	);
	for page in pages() {
		let file = if page.path == "/404.html" {
			out.join("404.html")
		} else {
			let dir = out.join(page.path.trim_start_matches('/'));
			fs::create_dir_all(&dir)?;
			sitemap.push_str(&format!("<url><loc>{SITE}{}</loc></url>\n", page.path));
			dir.join("index.html")
		};
		fs::write(file, render(page))?;
	}
	sitemap.push_str("</urlset>\n");
	fs::write(out.join("sitemap.xml"), sitemap)
}

fn main() -> io::Result<()> {
	let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/site");
	build(&out)?;
	println!("Built openbudget.app in target/site/");
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn public_routes_and_search_metadata() {
		let temp = tempfile::tempdir().unwrap();
		let out = temp.path();
		build(out).unwrap();
		let sitemap = fs::read_to_string(out.join("sitemap.xml")).unwrap();
		assert_eq!(sitemap.matches("<loc>").count(), 5);
		for (path, headline) in [
			("/privacy", "Privacy policy"),
			("/terms", "Terms of service"),
			("/support", "Support"),
			("/delete-account", "Deleting your account"),
		] {
			let page = fs::read_to_string(out.join(&path[1..]).join("index.html")).unwrap();
			assert!(sitemap.contains(&format!("<loc>{SITE}{path}</loc>")));
			assert!(page.contains(&format!("<title>{headline} | OpenBudget</title>")));
			assert!(page.contains(&format!(r#"rel="canonical" href="{SITE}{path}""#)));
			assert!(page.contains("mailto:support@kickjump.co"));
			assert!(page.contains("class=\"legal-section\""));
			assert!(!page.contains("/site.js"));
		}
		let missing = fs::read_to_string(out.join("404.html")).unwrap();
		assert!(missing.contains("noindex"));
		assert!(!missing.contains("canonical"));
		assert!(!sitemap.contains("404.html"));
		for asset in [
			"styles.css",
			"site.js",
			"og.png",
			"apple-touch-icon.png",
			"fonts/OFL.txt",
			"robots.txt",
			"_headers",
		] {
			assert!(out.join(asset).is_file(), "{asset}");
		}
		assert_eq!(
			fs::read_to_string(out.join("favicon.svg")).unwrap(),
			include_str!("../../../brand/mark-small.svg")
		);
	}

	#[test]
	fn optional_features_are_described_consistently() {
		let privacy = render(legal::privacy());
		for expected in [
			"Plaid",
			"Wallet sync is read-only",
			"RevenueCat",
			"Stripe",
			"Tinfoil",
			"tool requests and results",
			"without saving a chat transcript",
		] {
			assert!(privacy.contains(expected), "missing {expected}");
		}
		let support = render(legal::support());
		assert!(support.contains("Privacy mode"));
		let deletion = render(legal::delete_account());
		assert!(deletion.contains("Send deletion request"));
		for page in [privacy, support, deletion, render(legal::terms())] {
			for stale in ["PostHog", "Shorebird", "USDC", "within 30 days"] {
				assert!(!page.contains(stale), "obsolete claim about {stale}");
			}
		}
	}

	#[test]
	fn desk_works_as_a_static_budget_and_supplies_the_interactive_data() {
		let page = render(home::page());
		assert!(page.contains("application/ld+json"));
		assert!(page.contains(r#"src="/site.js""#));
		assert!(page.contains(">$1,050</output>"));
		assert_eq!(page.matches("type=\"range\"").count(), 4);
		assert_eq!(page.matches("data-sealed").count(), 1);
		let (_, data) = page.split_once("id=\"desk-data\">").unwrap();
		let data: serde_json::Value =
			serde_json::from_str(data.split_once("</script>").unwrap().0).unwrap();
		assert_eq!(data["currencies"][0]["start"], json!([300, 1350, 200, 100]));
		assert_eq!(data["envelopes"][1]["id"], "rent");
		for code in ["USD", "GBP", "EUR", "NGN"] {
			assert!(page.contains(&format!("value=\"{code}\"")));
		}
	}
}
