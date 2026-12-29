//! Bold, italic and code inside a paragraph, on every platform.
use leptoskit::native::Color;
use leptoskit::native::FontWeight;
use leptoskit::native::TextSpan;
use leptoskit::prelude::*;

/// A tint behind code that reads on light and dark paper alike.
pub(crate) const CODE: Color = Color::rgba(0x80, 0x78, 0xa0, 0x33);

/// Runs that wrap as one paragraph. The web's content policy refuses the
/// `style` attributes LeptosKit writes on spans, so there they are elements.
///
/// Once LeptosKit's spans work under that policy this can go, and callers can
/// use `Text::spans` themselves.
pub(crate) fn styled(runs: Vec<TextSpan>) -> Element {
	if cfg!(all(target_arch = "wasm32", feature = "web")) {
		RichText(html(&runs))
	} else {
		Text(String::new()).spans(runs)
	}
}

/// `runs` as the web draws them. Some are written by an AI, so words are
/// escaped, and `<strong>`, `<em>`, `<code>` and `<br>` are the only tags,
/// always without attributes.
pub(crate) fn html(runs: &[TextSpan]) -> String {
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

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_web_draws_styles_as_elements_and_words_as_words() {
		let bold = TextSpan::new("Every <update> & more").bold();
		let code = TextSpan::new("1000+100").background(CODE).italic();
		assert_eq!(
			html(&[bold, TextSpan::new("\n"), code]),
			"<strong>Every &lt;update&gt; &amp; more</strong><br><em><code>1000+100</code></em>"
		);
	}
}
