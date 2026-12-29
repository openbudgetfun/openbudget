//! A reply's words, drawn as the few things a model writes them in:
//! paragraphs, headings, lists, a table's rows, and bold.
//!
//! Words are only ever words. A link keeps its text and loses its address,
//! an image and a tag stay the characters they are, and nothing here can be
//! pressed, so a reply cannot pass itself off as part of the app.

use leptoskit::native::Role;
use leptoskit::native::TextSpan;
use leptoskit::prelude::*;

use crate::components::styled_text::styled;

/// A run of words in one weight.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Run {
	text: String,
	bold: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Block {
	Words(Vec<Run>),
	Heading(Vec<Run>),
	/// A list's item, with the mark drawn before it.
	Item(String, Vec<Run>),
}

/// `reply`, ready to draw.
pub(crate) fn view(reply: &str) -> Element {
	let mut blocks = blocks(reply);
	if let [Block::Words(runs)] = blocks.as_slice() {
		return words(runs).class("w-full text-base");
	}
	let mut column = View().class("w-full gap-2.5");
	let mut list = Vec::new();
	blocks.push(Block::Words(Vec::new()));
	for block in blocks {
		if let Block::Item(mark, runs) = &block {
			list.push(
				View()
					.role(Role::ListItem)
					.class("w-full flex-row gap-2")
					.child(
						Text(mark.clone())
							.aria_hidden(mark == BULLET)
							.class("min-w-4 text-base")
							.class(crate::theme::TEXT_INK_2),
					)
					.child(words(runs).class("min-w-0 flex-1 text-base")),
			);
			continue;
		}
		if !list.is_empty() {
			column = column.child(
				View()
					.role(Role::List)
					.class("w-full gap-1")
					.children(std::mem::take(&mut list)),
			);
		}
		match block {
			Block::Heading(runs) => {
				column = column.child(words(&runs).class("w-full pt-1 text-base font-semibold"));
			}
			Block::Words(runs) if !runs.is_empty() => {
				column = column.child(words(&runs).class("w-full text-base"));
			}
			Block::Words(_) | Block::Item(..) => {}
		}
	}
	column
}

fn words(runs: &[Run]) -> Element {
	if let [Run { text, bold: false }] = runs {
		return Text(text.clone());
	}
	styled(spans(runs))
}

fn spans(runs: &[Run]) -> Vec<TextSpan> {
	runs.iter()
		.map(|run| {
			let span = TextSpan::new(run.text.clone());
			if run.bold { span.bold() } else { span }
		})
		.collect()
}

const BULLET: &str = "•";

fn blocks(reply: &str) -> Vec<Block> {
	let mut blocks = Vec::new();
	let mut paragraph = String::new();
	let end = |paragraph: &mut String, blocks: &mut Vec<Block>| {
		if !paragraph.is_empty() {
			blocks.push(Block::Words(runs(&std::mem::take(paragraph))));
		}
	};
	for line in reply.lines() {
		let line = line.trim();
		let block = if line.is_empty() || line.starts_with("```") || is_rule(line) {
			end(&mut paragraph, &mut blocks);
			// The row over a table's line names its columns.
			if line.starts_with('|')
				&& let Some(last) = blocks.last_mut()
				&& let Block::Item(_, runs) = last
			{
				*last = Block::Heading(std::mem::take(runs));
			}
			continue;
		} else if let Some(heading) = heading(line) {
			Block::Heading(runs(heading))
		} else if let Some((mark, item)) = item(line) {
			Block::Item(mark, runs(item))
		} else if let Some(row) = row(line) {
			Block::Item(BULLET.to_owned(), runs(&row))
		} else {
			if !paragraph.is_empty() {
				paragraph.push('\n');
			}
			paragraph.push_str(line);
			continue;
		};
		end(&mut paragraph, &mut blocks);
		blocks.push(block);
	}
	end(&mut paragraph, &mut blocks);
	blocks
}

/// A line across the page, or the one under a table's headings.
fn is_rule(line: &str) -> bool {
	line.len() >= 3
		&& line.contains("--")
		&& line.chars().all(|c| matches!(c, '-' | '|' | ':' | ' '))
}

fn heading(line: &str) -> Option<&str> {
	let text = line.trim_start_matches('#');
	let depth = line.len() - text.len();
	((1..=6).contains(&depth) && text.starts_with(' ')).then(|| text.trim())
}

fn item(line: &str) -> Option<(String, &str)> {
	for mark in ["- ", "* ", "+ ", "• "] {
		if let Some(item) = line.strip_prefix(mark) {
			return Some((BULLET.to_owned(), item.trim()));
		}
	}
	let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
	let (number, rest) = line.split_at(digits);
	let item = rest
		.strip_prefix(". ")
		.or_else(|| rest.strip_prefix(") "))?;
	(1..=2)
		.contains(&digits)
		.then(|| (format!("{number}."), item.trim()))
}

/// A table's row as one line, since its columns do not fit a phone.
fn row(line: &str) -> Option<String> {
	let cells: Vec<&str> = line
		.strip_prefix('|')?
		.strip_suffix('|')?
		.split('|')
		.map(str::trim)
		.filter(|cell| !cell.is_empty())
		.collect();
	(!cells.is_empty()).then(|| cells.join(" · "))
}

/// `text` in runs, without the marks around bold, italic and code, and
/// without the address of a link. A mark that is never closed is itself.
fn runs(text: &str) -> Vec<Run> {
	let mut runs: Vec<Run> = Vec::new();
	let mut push = |text: &str, bold: bool| {
		if text.is_empty() {
			return;
		}
		match runs.last_mut() {
			Some(last) if last.bold == bold => last.text.push_str(text),
			_ => runs.push(Run {
				text: text.to_owned(),
				bold,
			}),
		}
	};
	for (number, part) in split_marked(text, "**").into_iter().enumerate() {
		push(&plain(part), number % 2 == 1);
	}
	runs
}

/// `text` cut at each pair of `mark`, so every second part was inside one.
fn split_marked<'a>(text: &'a str, mark: &str) -> Vec<&'a str> {
	let mut parts = Vec::new();
	let mut rest = text;
	while let Some((before, after)) = rest.split_once(mark)
		&& let Some((inside, left)) = after.split_once(mark)
		&& !inside.is_empty()
		&& inside.trim() == inside
	{
		parts.extend([before, inside]);
		rest = left;
	}
	parts.push(rest);
	parts
}

/// `text` without the marks of italic and code, and links as their words.
fn plain(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	let mut rest = text;
	while let Some(at) = rest.find(['`', '*', '[']) {
		let (before, marked) = rest.split_at(at);
		out.push_str(before);
		let (mark, inside) = marked.split_at(1);
		let unmarked = if mark == "[" {
			inside.split_once("](").and_then(|(words, after)| {
				let (address, left) = after.split_once(')')?;
				(!words.contains(['[', ']']) && !address.contains(char::is_whitespace))
					.then_some((words, left))
			})
		} else {
			inside
				.split_once(mark)
				.filter(|(words, _)| !words.is_empty() && words.trim() == *words)
		};
		if let Some((words, left)) = unmarked {
			out.push_str(words);
			rest = left;
		} else {
			out.push_str(mark);
			rest = inside;
		}
	}
	out.push_str(rest);
	out
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::components::styled_text::html;

	fn said(reply: &str) -> Vec<String> {
		let line = |runs: &[Run]| -> String {
			runs.iter()
				.map(|run| {
					if run.bold {
						format!("<{}>", run.text)
					} else {
						run.text.clone()
					}
				})
				.collect()
		};
		blocks(reply)
			.iter()
			.map(|block| match block {
				Block::Words(runs) => line(runs),
				Block::Heading(runs) => format!("# {}", line(runs)),
				Block::Item(mark, runs) => format!("{mark} {}", line(runs)),
			})
			.collect()
	}

	#[test]
	fn the_marks_a_model_writes_are_drawn_and_not_shown() {
		assert_eq!(
			said(
				"Groceries has **£230.20** left.\n\nUse `Plan` or *Reflect*, see [the guide](https://x.test/a)."
			),
			[
				"Groceries has <£230.20> left.",
				"Use Plan or Reflect, see the guide."
			]
		);
		assert_eq!(
			said("## This month\n- **Rent**: £950\n* Bills\n2. Later\n\n---\nDone."),
			[
				"# This month",
				"• <Rent>: £950",
				"• Bills",
				"2. Later",
				"Done."
			]
		);
		assert_eq!(
			said("| Day | Total |\n|---|---:|\n| Wednesday | £659.76 |"),
			["# Day · Total", "• Wednesday · £659.76"]
		);
	}

	#[test]
	fn everything_else_stays_as_it_was_written() {
		for text in [
			"SQ *8841 LONDON took £18.40",
			"2 * 3 * 4 = 24",
			"**never closed",
			"-£20.68 this month",
			"2026. That was the year",
			"First [1], then [2] (see below).",
			"<b>not a tag</b> {x}",
			"Two lines\nof one paragraph",
		] {
			assert_eq!(said(text), [text], "{text}");
		}
	}

	/// The HTML each of a reply's blocks is on the web, once LeptosKit has
	/// been through it too.
	fn on_the_web(reply: &str) -> Vec<String> {
		blocks(reply)
			.iter()
			.map(|block| match block {
				Block::Words(runs) | Block::Heading(runs) | Block::Item(_, runs) => {
					RichText(html(&spans(runs)))
						.props
						.rich_html()
						.unwrap_or_default()
				}
			})
			.collect()
	}

	#[test]
	fn the_web_draws_bold_as_an_element() {
		assert_eq!(
			on_the_web("Groceries has **£230.20** left.\nWell **done**.\n\n- **Rent**: £950"),
			[
				"Groceries has <strong>£230.20</strong> left.<br>Well <strong>done</strong>.",
				"<strong>Rent</strong>: £950"
			]
		);
	}

	#[test]
	fn a_replys_own_tags_are_words_on_the_web() {
		for (reply, html) in [
			(
				"**Hi** <img src=x onerror=alert(1)>",
				"<strong>Hi</strong> &lt;img src=x onerror=alert(1)&gt;",
			),
			(
				"**Hi** <script>alert(1)</script>",
				"<strong>Hi</strong> &lt;script&gt;alert(1)&lt;/script&gt;",
			),
			(
				"**Hi** &lt;b&gt; &#60;i&#62;",
				"<strong>Hi</strong> &amp;lt;b&amp;gt; &amp;#60;i&amp;#62;",
			),
			(
				r#"**Say "hi"** and 'bye' "><a href='x'>"#,
				r#"<strong>Say "hi"</strong> and 'bye' "&gt;&lt;a href='x'&gt;"#,
			),
			(
				r#"**<a href="https://x.test" style="color:red">Press</a>** me"#,
				r#"<strong>&lt;a href="https://x.test" style="color:red"&gt;Press&lt;/a&gt;</strong> me"#,
			),
			(
				"**</strong><button>** Pay",
				"<strong>&lt;/strong&gt;&lt;button&gt;</strong> Pay",
			),
			("<**img src=x**>", "&lt;<strong>img src=x</strong>&gt;"),
		] {
			assert_eq!(on_the_web(reply), [html], "{reply}");
		}
	}

	#[test]
	fn a_device_draws_bold_as_a_span() {
		let drawn = view("Groceries has **£230.20** left.");
		assert_eq!(drawn.props.rich_html(), None);
		assert_eq!(
			drawn.props.spans.clone().unwrap(),
			[
				TextSpan::new("Groceries has "),
				TextSpan::new("£230.20").bold(),
				TextSpan::new(" left."),
			]
		);
	}
}
