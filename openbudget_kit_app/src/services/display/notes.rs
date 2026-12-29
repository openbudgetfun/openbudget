//! What changed in this release, read from the notes `build.rs` bundles.
use leptoskit::native::Color;
use leptoskit::native::FontWeight;
use leptoskit::native::Role;
use leptoskit::native::TextSpan;
use markdown::mdast::Node;

use super::*;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::planning;

#[cfg(test)]
mod bundle;

/// This release's notes as `bundle::slim` leaves them. Empty when the release
/// has none.
const BUNDLED: &str = include_str!(concat!(env!("OUT_DIR"), "/release_notes.json"));

/// A tint behind code that reads on light and dark paper alike.
const CODE: Color = Color::rgba(0x80, 0x78, 0xa0, 0x33);

const BULLET: &str = "•";

/// The sections to show, or `None` when there is nothing to read.
pub(super) fn current() -> Option<Value> {
	#[cfg(test)]
	if let Some((_, source)) = TEST_NOTES.get() {
		return serde_json::from_str(&bundle::slim(source?).ok()??).ok();
	}
	serde_json::from_str(BUNDLED).ok()
}

pub(super) fn current_available() -> bool {
	current().is_some()
}

pub(super) fn title() -> String {
	En.whats_new_in(release())
}

/// An entry's Markdown: paragraphs, lists, code, bold and links.
fn details(text: &str) -> Element {
	let root = markdown::to_mdast(text, &markdown::ParseOptions::default()).ok();
	blocks(
		root.as_ref()
			.and_then(Node::children)
			.map_or(&[][..], Vec::as_slice),
	)
}

fn blocks(nodes: &[Node]) -> Element {
	View().class("gap-2").children(nodes.iter().filter_map(block))
}

fn block(node: &Node) -> Option<Element> {
	Some(match node {
		Node::Paragraph(paragraph) => words(&paragraph.children),
		Node::Heading(heading) => words(&heading.children).class("font-semibold"),
		Node::Blockquote(quote) => blocks(&quote.children),
		Node::Code(code) => styled(vec![TextSpan::new(&code.value).background(CODE)]),
		Node::List(list) => {
			let start = list.start.filter(|_| list.ordered);
			View().role(Role::List).class("gap-1").children(
				list.children.iter().zip(0..).map(|(item, index)| {
					let mark = start
						.map_or_else(|| BULLET.to_owned(), |first| format!("{}.", first + index));
					View()
						.role(Role::ListItem)
						.class("flex-row gap-2")
						.child(Text(mark.clone()).aria_hidden(mark == BULLET))
						.child(
							blocks(item.children().map_or(&[][..], Vec::as_slice))
								.class("min-w-0 flex-1"),
						)
				}),
			)
		}
		_ => return None,
	})
}

/// One paragraph. A link keeps its words in the sentence and is offered
/// under it, where it can be pressed on the web and on a device alike.
fn words(nodes: &[Node]) -> Element {
	let mut runs = Vec::new();
	let mut links = Vec::new();
	inline(nodes, &TextSpan::default(), &mut runs, &mut links);
	let words = styled(runs);
	if links.is_empty() {
		return words;
	}
	View().child(words).children(
		links
			.into_iter()
			.map(|(label, url)| planning::external_link(label, url)),
	)
}

/// Runs that wrap as one paragraph. The web's content policy refuses the
/// `style` attributes LeptosKit writes on spans, so there they are elements.
fn styled(runs: Vec<TextSpan>) -> Element {
	if cfg!(all(target_arch = "wasm32", feature = "web")) {
		RichText(html(&runs))
	} else {
		Text(String::new()).spans(runs)
	}
}

fn html(runs: &[TextSpan]) -> String {
	runs.iter()
		.map(|run| {
			let mut html = run
				.text
				.replace('&', "&amp;")
				.replace('<', "&lt;")
				.replace('>', "&gt;")
				.replace('\n', "<br>");
			if run.background == Some(CODE) {
				html = format!("<code>{html}</code>");
			}
			if run.italic == Some(true) {
				html = format!("<em>{html}</em>");
			}
			if run.font_weight == Some(FontWeight::Bold) {
				html = format!("<strong>{html}</strong>");
			}
			html
		})
		.collect()
}

fn inline(
	nodes: &[Node],
	style: &TextSpan,
	runs: &mut Vec<TextSpan>,
	links: &mut Vec<(String, String)>,
) {
	let run = |text: String| TextSpan {
		text,
		..style.clone()
	};
	for node in nodes {
		match node {
			// A line break in the source is only a space.
			Node::Text(text) => runs.push(run(text.value.replace('\n', " "))),
			Node::InlineCode(code) => runs.push(run(code.value.clone()).background(CODE)),
			Node::Break(_) => runs.push(run("\n".into())),
			Node::Strong(strong) => {
				let bold = TextSpan {
					font_weight: Some(FontWeight::Bold),
					..style.clone()
				};
				inline(&strong.children, &bold, runs, links);
			}
			Node::Emphasis(emphasis) => {
				inline(&emphasis.children, &style.clone().italic(), runs, links);
			}
			Node::Link(link) => {
				let from = runs.len();
				inline(&link.children, style, runs, links);
				if link.url.starts_with("https://") {
					let label = runs[from..].iter().map(|run| run.text.as_str()).collect();
					links.push((label, link.url.clone()));
				}
			}
			_ => {
				if let Some(children) = node.children() {
					inline(children, style, runs, links);
				}
			}
		}
	}
}

fn body(notes: Option<Value>) -> Element {
	let mut body = View().test_id("release-notes").class("gap-3");
	let Some(sections) = notes else {
		return body.child(Text(En.whats_new_missing()));
	};
	for section in sections.as_array().into_iter().flatten() {
		body = body.child(calm::section_heading(
			section["title"].as_str().unwrap_or_default(),
		));
		for entry in section["entries"].as_array().into_iter().flatten() {
			body = body
				.child(
					Text(entry["summary"].as_str().unwrap_or_default().to_owned())
						.class("font-semibold"),
				)
				.child(details(
					entry["details_markdown"].as_str().unwrap_or_default(),
				));
		}
	}
	body
}

pub(super) fn content(done: impl Fn() + Send + Sync + 'static) -> Element {
	body(current()).child(calm::action(En.whats_new_done()).on_press(done))
}

/// The title row of the sheet Settings opens, which stays put as it scrolls.
pub(super) fn header(close: impl Fn() + Send + Sync + 'static) -> Element {
	View()
		.class("flex-row items-center justify-between gap-2")
		.child(calm::section_heading(&title()))
		.child(ledger_layout::icon_button(En.whats_new_close(), Icon::Close).on_press(close))
}

/// The whole screen, the one time it opens by itself after an update.
pub(super) fn sheet(done: impl Fn() + Send + Sync + 'static) -> Element {
	ScrollView()
		.class("h-screen w-full pt-safe")
		.class(crate::theme::BODY)
		.class(crate::theme::BG_PAPER)
		.class(crate::theme::TEXT_INK)
		.child(
			View()
				.class("w-full max-w-[40rem] self-center gap-3 p-6")
				.child(calm::title(&title()))
				.child(content(done)),
		)
}

#[cfg(test)]
mod tests {
	use super::*;
	use leptoskit_testing::Finder;
	use leptoskit_testing::WidgetTester;

	const FIXTURE: &str = include_str!("2.4.0.json");

	fn sections(source: &str) -> Value {
		serde_json::from_str(&bundle::slim(source).unwrap().unwrap()).unwrap()
	}

	#[test]
	fn keeps_sections_and_entries_and_nothing_else() {
		let data = sections(FIXTURE);
		assert_eq!(data.as_array().unwrap().len(), 2);
		assert_eq!(data[0]["title"], "New");
		let entry = data[0]["entries"][0].as_object().unwrap();
		assert_eq!(entry.len(), 2);
		assert!(entry.contains_key("details_markdown"));
		assert_eq!(entry["summary"], "See what changed after each update");
		let kept = data.to_string();
		assert!(!kept.contains("releases/tag"));
		assert!(!kept.contains("A small release"));
	}

	#[test]
	fn leaves_out_what_is_not_for_people() {
		let source = r#"{"sections":[
			{"title":"New","entries":[{"summary":"Seen","change_type":"user_feat"}]},
			{"title":"Store release required","entries":[{"summary":"Unseen","change_type":"native"}]}
		]}"#;
		let kept = sections(source).to_string();
		assert!(kept.contains("Seen") && !kept.contains("Unseen") && !kept.contains("Store"));
		assert_eq!(
			bundle::slim(r#"{"sections":[{"title":"CI","entries":[{"summary":"x","change_type":"ci"}]}]}"#),
			Ok(None)
		);
		assert_eq!(bundle::slim(r#"{"sections":[]}"#), Ok(None));
	}

	#[test]
	fn an_invalid_file_is_refused() {
		for source in [
			"{not json",
			r#"["a list"]"#,
			r#"{"sections":"New"}"#,
			r#"{"sections":[{"title":4,"entries":[]}]}"#,
			r#"{"sections":[{"title":"New","entries":[{"summary":4}]}]}"#,
			r#"{"sections":[{"title":"New","entries":[{"summary":"x","details_markdown":4}]}]}"#,
		] {
			assert!(bundle::slim(source).is_err(), "{source}");
		}
	}

	/// The release PR writes this file, so a bad one fails there.
	#[test]
	fn this_releases_file_is_readable_and_bundled() {
		let path = format!(
			"{}/../docs/release-notes/{}.json",
			env!("CARGO_MANIFEST_DIR"),
			crate::VERSION
		);
		let expected = match std::fs::read_to_string(path) {
			Ok(source) => bundle::slim(&source).unwrap().unwrap_or_default(),
			Err(error) => {
				assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
				String::new()
			}
		};
		// The same notes, whatever order the build wrote the keys in.
		let read = |json: &str| serde_json::from_str::<Value>(json).ok();
		assert_eq!(read(BUNDLED), read(&expected));
		assert_eq!(BUNDLED.is_empty(), expected.is_empty());
	}

	fn render(source: &'static str) -> WidgetTester {
		WidgetTester::new(move || details(source), 390., 844.).unwrap()
	}

	fn spans(tester: &WidgetTester, text: &str) -> Vec<TextSpan> {
		tester.find(&Finder::text(text)).unwrap().props.spans.clone().unwrap()
	}

	#[test]
	fn paragraphs_lists_and_bold() {
		let t = render(
			"First paragraph.\n\n- **Every update.** Read what changed.\n- A second item.\n\n1. One\n2. Two\n\nLast paragraph.",
		);
		for text in ["First paragraph.", "Last paragraph.", "A second item.", "1.", "2.", "Two"] {
			t.find(&Finder::text(text)).unwrap();
		}
		assert_eq!(t.find_all(&Finder::text("•")).len(), 2);
		let runs = spans(&t, "Every update. Read what changed.");
		assert_eq!(runs[0].font_weight, Some(FontWeight::Bold));
		assert_eq!(runs[1].font_weight, None);
	}

	#[test]
	fn code_stays_in_its_sentence() {
		let t = render("Type a sum such as `1000+100`\nand press Enter.");
		let runs = spans(&t, "Type a sum such as 1000+100 and press Enter.");
		assert_eq!(runs[1].text, "1000+100");
		assert_eq!(runs[1].background, Some(CODE));
		assert_eq!(runs[0].background, None);
	}

	#[test]
	fn a_link_keeps_its_words_and_can_be_pressed() {
		let t = render("Read [the guide](https://openbudget.fun) first.");
		t.find(&Finder::text("Read the guide first.")).unwrap();
		t.find(&Finder::aria_role(Role::Link, "the guide")).unwrap();
		let t = render("Not [this](javascript:alert(1)) one.");
		t.find(&Finder::text("Not this one.")).unwrap();
		assert!(t.find_all(&Finder::aria_role(Role::Link, "this")).is_empty());
	}

	#[test]
	fn the_web_draws_styles_as_elements_and_words_as_words() {
		let bold = TextSpan::new("Every <update> & more").bold();
		let code = TextSpan::new("1000+100").background(CODE).italic();
		assert_eq!(
			html(&[bold, TextSpan::new("\n"), code]),
			"<strong>Every &lt;update&gt; &amp; more</strong><br><em><code>1000+100</code></em>"
		);
	}

	#[test]
	fn empty_details() {
		assert!(details("   ").children.is_empty());
	}
}
