//! The branded invoice email, laid out with `leptoskit_email`.

use leptoskit_email::prelude::*;
use serde::Deserialize;

use crate::Message;
use crate::address::looks_like_email;
use crate::shell::SMALL_LOCKUP;
use crate::shell::Tone;
use crate::shell::action;
use crate::shell::document;
use crate::shell::lockup;
use crate::shell::snug;
use crate::shell::tone;

/// Which email the server asked for.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
	Invoice,
	Reminder,
}

/// The business's look.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Brand {
	pub name: String,
	pub accent: String,
	pub logo_url: Option<String>,
}

/// The invoice the email is about, every figure already written out.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
	pub number: String,
	pub customer_name: String,
	pub total: String,
	pub amount_due: String,
	pub due_date: String,
	pub late: bool,
	pub view_url: String,
}

/// Payload for rendering and delivering a branded invoice or reminder email.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceEmail {
	#[serde(rename = "type")]
	pub kind_of_message: String,
	pub kind: Kind,
	pub to: String,
	pub reply_to: Option<String>,
	pub subject: String,
	pub preview: String,
	pub brand: Brand,
	pub invoice: Summary,
	pub message: Option<String>,
	pub payment_details: Option<String>,
	pub footer: Option<String>,
}

/// Why a request was refused. Never echoes the request.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum Invalid {
	#[error("not an invoice email")]
	Type,
	#[error("the recipient is not an email address")]
	Recipient,
	#[error("a field is too long")]
	TooLong,
	#[error("a link is not http or https")]
	Link,
}

const MAX_SHORT: usize = 300;
const MAX_LONG: usize = 2_000;
const FALLBACK_ACCENT: &str = "#0F766E";

impl InvoiceEmail {
	/// Checks the fields a renderer or a mail provider could trip on.
	pub fn validate(&self) -> Result<(), Invalid> {
		if self.kind_of_message != "invoice_email" {
			return Err(Invalid::Type);
		}
		if !looks_like_email(&self.to) {
			return Err(Invalid::Recipient);
		}
		if let Some(reply) = &self.reply_to
			&& !looks_like_email(reply)
		{
			return Err(Invalid::Recipient);
		}
		let short = [
			&self.subject,
			&self.preview,
			&self.brand.name,
			&self.invoice.number,
			&self.invoice.customer_name,
			&self.invoice.total,
			&self.invoice.amount_due,
			&self.invoice.due_date,
		];
		if short.iter().any(|text| text.chars().count() > MAX_SHORT)
			|| self.subject.contains(['\r', '\n'])
		{
			return Err(Invalid::TooLong);
		}
		let long = [&self.message, &self.payment_details, &self.footer];
		if long.iter().any(|text| {
			text.as_ref()
				.is_some_and(|text| text.chars().count() > MAX_LONG)
		}) {
			return Err(Invalid::TooLong);
		}
		if !web_link(&self.invoice.view_url)
			|| self
				.brand
				.logo_url
				.as_ref()
				.is_some_and(|url| !web_link(url))
		{
			return Err(Invalid::Link);
		}
		Ok(())
	}
}

fn web_link(url: &str) -> bool {
	url.len() <= 2_048 && (url.starts_with("https://") || url.starts_with("http://"))
}

/// The accent when it is `#RRGGBB`, otherwise a calm teal.
fn accent(color: &str) -> String {
	let valid = color.len() == 7
		&& color.starts_with('#')
		&& color[1..].chars().all(|c| c.is_ascii_hexdigit());
	if valid {
		color.to_ascii_uppercase()
	} else {
		FALLBACK_ACCENT.into()
	}
}

/// The red, green and blue of a checked `#RRGGBB`.
fn channels(color: &str) -> [u8; 3] {
	[1, 3, 5].map(|start| u8::from_str_radix(&color[start..start + 2], 16).unwrap_or(0))
}

/// Black or white, whichever reads better on `accent`.
fn ink_on(accent: &str) -> &'static str {
	const DARK: &str = "#16111F";
	const LIGHT: &str = "#FFFFFF";
	if contrast(accent, DARK) > contrast(accent, LIGHT) {
		DARK
	} else {
		LIGHT
	}
}

/// WCAG contrast between two colours, from 1 to 21.
fn contrast(one: &str, other: &str) -> f64 {
	let luminance = |color: &str| {
		let [red, green, blue] = channels(color).map(|channel| {
			let share = f64::from(channel) / 255.0;
			if share <= 0.040_45 {
				share / 12.92
			} else {
				((share + 0.055) / 1.055).powf(2.4)
			}
		});
		0.2126 * red + 0.7152 * green + 0.0722 * blue
	};
	let (one, other) = (luminance(one), luminance(other));
	(one.max(other) + 0.05) / (one.min(other) + 0.05)
}

/// `accent` moved towards `end` until words in it read on `ground` (AA,
/// 4.5:1). A business picks its colour for a white page, so a pale one needs
/// help in the day and a dark one at night.
fn readable(accent: &str, ground: &str, end: &str) -> String {
	let (from, to) = (channels(accent), channels(end));
	(0..=20_u16)
		.map(|step| {
			let mix = |index: usize| {
				(u16::from(from[index]) * (20 - step) + u16::from(to[index]) * step) / 20
			};
			format!("#{:02X}{:02X}{:02X}", mix(0), mix(1), mix(2))
		})
		.find(|color| contrast(color, ground) >= 4.5)
		.unwrap_or_else(|| end.to_owned())
}

// Neutral on purpose: the only colour in the email is the business's.
const PAGE: Tone = tone("#F6F5F9", "#121016");
const SHEET: Tone = tone("#FFFFFF", "#1D1A25");
const PANEL: Tone = tone("#F7F5FA", "#292534");
const LINE: Tone = tone("#E4DFEA", "#3A3547");
const INK: Tone = tone("#16111F", "#F4F1F8");
const MUTED: Tone = tone("#6B6478", "#B3ACC2");

fn words(text: impl Into<String>) -> Element {
	Text(text)
		.class("text-[15px] leading-[23px]")
		.class(INK.text())
		.style("word-break", "break-word")
}

fn note(text: impl Into<String>) -> Element {
	Text(text)
		.class("text-[13px] leading-[19px]")
		.class(MUTED.text())
		.style("word-break", "break-word")
}

fn label(text: &str) -> Element {
	note(text).class("text-[12px] uppercase tracking-[1px]")
}

fn paragraphs(text: &str) -> Vec<Element> {
	text.lines()
		.map(str::trim)
		.filter(|line| !line.is_empty())
		.map(|line| words(line).class("m-0"))
		.collect()
}

fn band() -> Element {
	Section().class("px-[32px] max-sm:px-[20px]")
}

/// The business's logo, on a white label so a dark one still shows at night,
/// or its name.
fn masthead(brand: &Brand, name: &str, accent: Tone<'_>) -> Element {
	match &brand.logo_url {
		Some(logo) => Img(logo, name)
			.height("44")
			.class("rounded-[6px] text-[20px] font-semibold")
			.style("background-color", "#FFFFFF")
			.style("color", "#16111F")
			.style("height", "auto")
			.style("max-height", "44px")
			.style("width", "auto")
			.style("max-width", "100%")
			.class("dark:p-[6px]"),
		None => Text(name)
			.class("m-0 text-[20px] leading-[28px] font-semibold")
			.class(accent.text())
			.style("word-break", "break-word"),
	}
}

/// OpenBudget's one line: who sent the email, and with what.
fn sent_with(business: &str) -> Element {
	Section()
		.class("pt-[12px]")
		.child(snug([
			Column().valign("middle").child(
				Text(format!("Sent by {business} with"))
					.class("m-0 text-[12px] leading-[18px]")
					.class(MUTED.text())
					.style("word-break", "break-word"),
			),
			Column()
				.valign("middle")
				.width(SMALL_LOCKUP.0.to_string())
				.child(lockup(SMALL_LOCKUP)),
		]))
		.plain_text_as(format!("Sent by {business} with OpenBudget."))
}

/// The subject, plain text and HTML of one email.
#[must_use]
pub fn render(email: &InvoiceEmail) -> Message {
	let accent = accent(&email.brand.accent);
	// Words in the accent sit on the panel, the sheet's less contrasting half.
	let on_paper = readable(&accent, PANEL.day, "#000000");
	let at_night = readable(&accent, PANEL.night, "#FFFFFF");
	let figure = Tone {
		day: &on_paper,
		night: &at_night,
	};
	let fill = Tone {
		day: &accent,
		night: &at_night,
	};
	let on_fill = Tone {
		day: ink_on(&accent),
		night: ink_on(&at_night),
	};
	let summary = &email.invoice;
	let business = email.brand.name.trim();

	let heading = match (email.kind, summary.late) {
		(Kind::Invoice, _) => format!("Invoice {}", summary.number),
		(Kind::Reminder, false) => format!("Invoice {} is due soon", summary.number),
		(Kind::Reminder, true) => format!("Invoice {} is overdue", summary.number),
	};
	let lead = match (email.kind, summary.late) {
		(Kind::Invoice, _) => format!(
			"{business} has sent you invoice {} for {}, due on {}.",
			summary.number, summary.total, summary.due_date
		),
		(Kind::Reminder, false) => format!(
			"A friendly reminder that invoice {} from {business} is due on {}.",
			summary.number, summary.due_date
		),
		(Kind::Reminder, true) => format!(
			"Invoice {} from {business} was due on {} and {} is still unpaid.",
			summary.number, summary.due_date, summary.amount_due
		),
	};
	let greeting = if summary.customer_name.trim().is_empty() {
		"Hello,".to_owned()
	} else {
		format!("Hello {},", summary.customer_name.trim())
	};

	let mut card = Container()
		.class("max-w-[560px] rounded-[12px] border overflow-hidden")
		.class(SHEET.fill())
		.class(LINE.edge())
		.child(
			Section().class(fill.fill()).child(
				Element::new("div")
					.style("font-size", "1px")
					.style("line-height", "6px")
					.style("height", "6px")
					.child("\u{a0}"),
			),
		)
		.child(
			band()
				.class("pt-[28px] pb-[8px]")
				.child(masthead(&email.brand, business, figure))
				.child(
					Heading(heading)
						.class("mt-[20px] mb-0 text-[22px] leading-[30px] font-semibold")
						.class(INK.text())
						.style("word-break", "break-word"),
				),
		)
		.child(
			band()
				.child(words(greeting).class("mt-[16px] mb-[8px]"))
				.child(words(lead).class("mt-0 mb-[8px]")),
		);

	if let Some(message) = written(email.message.as_deref()) {
		// Email clients size a section to the full width, so the inset comes
		// from an outer section's padding rather than the box's margin.
		card = card.child(
			band().class("py-[8px]").child(
				Section()
					.class("px-[16px] py-[12px] rounded-[10px]")
					.class(PANEL.fill())
					.children(paragraphs(message)),
			),
		);
	}

	card = card
		.child(
			band().class("pt-[16px]").child(
				Section()
					.class("p-[20px] rounded-[10px]")
					.class(PANEL.fill())
					.child(label("Amount due").class("m-0"))
					.child(
						Text(summary.amount_due.clone())
							.class("mt-[4px] mb-[4px] text-[28px] leading-[34px] font-semibold")
							.class(figure.text())
							.style("word-break", "break-word"),
					)
					.child(
						note(format!(
							"Due {} · Invoice {}",
							summary.due_date, summary.number
						))
						.class("m-0"),
					),
			),
		)
		.child(
			band().class("pt-[20px]").child(action(
				"View and download the invoice",
				&summary.view_url,
				Column()
					.attr("bgcolor", &accent)
					.class("rounded-[8px]")
					.class(fill.fill()),
				&format!(
					"px-[20px] py-[13px] text-[15px] font-semibold {}",
					on_fill.text()
				),
			)),
		);

	if let Some(details) = written(email.payment_details.as_deref()) {
		card = card.child(
			band()
				.child(label("How to pay").class("mt-0 mb-[4px]"))
				.children(paragraphs(details))
				.child(
					note(format!(
						"Please use {} as the payment reference.",
						summary.number
					))
					.class("mt-[4px] mb-[12px]"),
				),
		);
	}

	if let Some(reply) = &email.reply_to {
		card = card.child(
			band().child(
				note("")
					.class("mt-0 mb-[8px]")
					.child("Questions? Write to ")
					.child(
						Link(reply.trim(), format!("mailto:{}", reply.trim()))
							.class(figure.text())
							.plain_text_as(reply.trim()),
					)
					.child("."),
			),
		);
	}

	let mut foot = band()
		.class("pt-[8px] pb-[20px]")
		.child(Hr().class("my-[12px]").class(LINE.edge()));
	if let Some(footer) = written(email.footer.as_deref()) {
		foot = foot.child(note(footer.trim()).class("m-0 text-[12px] leading-[18px]"));
	}
	card = card.child(foot.child(sent_with(business)));

	let RenderedEmail { html, text } = leptoskit_email::render(&document(
		&email.subject,
		&email.preview,
		"",
		Body()
			.class("font-sans py-[32px] px-[12px]")
			.class(PAGE.fill())
			.child(card),
	));
	Message {
		subject: email.subject.clone(),
		text,
		html,
	}
}

/// What was written, unless it is blank.
fn written(text: Option<&str>) -> Option<&str> {
	text.filter(|text| !text.trim().is_empty())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::samples::invoice as sample;

	#[test]
	fn renders_the_brand_amount_and_link() {
		let rendered = render(&sample());

		assert_eq!(rendered.subject, "Invoice INV-0001 from Acme Studio");
		assert!(rendered.html.contains("#7C3AED"));
		assert!(
			rendered
				.html
				.contains("https://api.example/invoices/token.pdf")
		);
		assert!(
			rendered
				.html
				.contains("https://api.example/invoices/logo/abc")
		);
		assert!(rendered.html.contains("£1,440.00"));
		assert!(rendered.text.contains("View and download the invoice"));
		assert!(rendered.text.contains("Sort code 00-00-00"));
		assert!(rendered.text.contains("Thanks for a great project."));
	}

	#[test]
	fn escapes_what_customers_and_owners_typed() {
		let rendered = render(&sample());

		assert!(!rendered.html.contains("Customer <Co>"));
		assert!(rendered.html.contains("Customer &lt;Co&gt;"));
	}

	#[test]
	fn words_reminders_by_whether_they_are_late() {
		let mut email = sample();
		email.kind = Kind::Reminder;
		let soon = render(&email);
		email.invoice.late = true;
		let late = render(&email);

		assert!(soon.text.contains("is due soon"));
		assert!(late.text.contains("is overdue"));
		assert!(late.text.contains("still unpaid"));
	}

	#[test]
	fn picks_readable_button_text_and_a_safe_accent() {
		assert_eq!(ink_on("#7C3AED"), "#FFFFFF");
		assert_eq!(ink_on("#FDE047"), "#16111F");
		assert_eq!(accent("red; background:url(x)"), FALLBACK_ACCENT);
		assert_eq!(accent("#abcdef"), "#ABCDEF");
	}

	#[test]
	fn refuses_what_could_break_a_header_or_a_link() {
		let mut email = sample();
		email.subject = "Hi\r\nBcc: everyone@example.com".into();
		assert_eq!(email.validate(), Err(Invalid::TooLong));

		let mut email = sample();
		email.to = "a@b.example, c@d.example".into();
		assert_eq!(email.validate(), Err(Invalid::Recipient));

		let mut email = sample();
		email.invoice.view_url = "javascript:alert(1)".into();
		assert_eq!(email.validate(), Err(Invalid::Link));

		let mut email = sample();
		email.kind_of_message = "email".into();
		assert_eq!(email.validate(), Err(Invalid::Type));

		assert_eq!(sample().validate(), Ok(()));
	}

	#[test]
	fn keeps_words_in_the_accent_readable_day_and_night() {
		for accent in ["#7C3AED", "#FDE047", "#111111", "#FFFFFF", "#0F766E"] {
			let day = readable(accent, PANEL.day, "#000000");
			let night = readable(accent, PANEL.night, "#FFFFFF");
			assert!(contrast(&day, PANEL.day) >= 4.5, "{accent} by day");
			assert!(contrast(&night, PANEL.night) >= 4.5, "{accent} at night");
			assert!(contrast(&night, ink_on(&night)) >= 4.5, "{accent} button");
		}
		// A colour that already reads is left alone.
		assert_eq!(readable("#7C3AED", PANEL.day, "#000000"), "#7C3AED");
		assert!((contrast("#000000", "#FFFFFF") - 21.0).abs() < 0.01);
	}

	#[test]
	fn openbudget_is_one_line_at_the_end() {
		let rendered = render(&sample());
		assert!(
			rendered
				.text
				.ends_with("Sent by Acme Studio with OpenBudget.")
		);
		assert_eq!(rendered.text.matches("OpenBudget").count(), 1);
	}
}
