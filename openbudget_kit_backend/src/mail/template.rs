//! The branded invoice email, laid out with `leptoskit_email`.

use leptoskit_email::prelude::*;
use serde::Deserialize;

/// Which email the server asked for.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Kind {
	Invoice,
	Reminder,
}

/// The business's look.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Brand {
	pub name: String,
	pub accent: String,
	pub logo_url: Option<String>,
}

/// The invoice the email is about, every figure already written out.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Summary {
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
pub(crate) struct InvoiceEmail {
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
pub(crate) enum Invalid {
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
	pub(crate) fn validate(&self) -> Result<(), Invalid> {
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

fn looks_like_email(text: &str) -> bool {
	let text = text.trim();
	let Some((local, domain)) = text.split_once('@') else {
		return false;
	};
	text.len() <= 254
		&& !local.is_empty()
		&& domain.contains('.')
		&& !text.contains(|c: char| c.is_whitespace() || "<>,;\"".contains(c))
		&& !domain.contains('@')
}

/// Stricter recipient check for authentication emails.
pub(crate) fn valid_recipient(text: &str) -> bool {
	let text = text.trim();
	if text.is_empty() || text.len() > 254 || !text.is_ascii() {
		return false;
	}
	if text.contains(|c: char| c.is_ascii_control() || c.is_whitespace() || "<>,;\"".contains(c)) {
		return false;
	}
	let Some((local, domain)) = text.split_once('@') else {
		return false;
	};
	if local.is_empty()
		|| local.len() > 64
		|| domain.is_empty()
		|| domain.len() > 253
		|| domain.contains('@')
		|| local.starts_with('.')
		|| local.ends_with('.')
		|| local.contains("..")
	{
		return false;
	}
	if !local
		.bytes()
		.all(|b| b.is_ascii_alphanumeric() || b".!#$%&'*+-/=?^_`{|}~".contains(&b))
	{
		return false;
	}
	let labels: Vec<&str> = domain.split('.').collect();
	labels.len() >= 2
		&& labels.iter().all(|label| {
			!label.is_empty()
				&& label.len() <= 63
				&& label
					.bytes()
					.all(|b| b.is_ascii_alphanumeric() || b == b'-')
				&& !label.starts_with('-')
				&& !label.ends_with('-')
		})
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

/// Black or white, whichever reads better on `accent`.
fn ink_on(accent: &str) -> &'static str {
	let channel = |start: usize| u32::from_str_radix(&accent[start..start + 2], 16).unwrap_or(0);
	let (red, green, blue) = (channel(1), channel(3), channel(5));
	// ITU-R BT.601 luma, enough to pick a readable text colour.
	if red * 299 + green * 587 + blue * 114 > 150_000 {
		"#16111F"
	} else {
		"#FFFFFF"
	}
}

fn paragraphs(text: &str) -> Vec<Element> {
	text.lines()
		.map(str::trim)
		.filter(|line| !line.is_empty())
		.map(|line| Text(line).class("m-0 text-[14px] leading-[22px] text-[#16111f]"))
		.collect()
}

/// The subject, plain text and HTML of one email.
pub(crate) fn render(email: &InvoiceEmail) -> (String, RenderedEmail) {
	let accent = accent(&email.brand.accent);
	let ink = ink_on(&accent);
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

	let masthead = match &email.brand.logo_url {
		Some(logo) => Img(logo, business).class("h-[44px] w-auto"),
		None => Text(business).class(format!(
			"m-0 text-[20px] leading-[28px] font-semibold text-[{accent}]"
		)),
	};

	let mut card = Container()
		.class("max-w-[560px] bg-[#ffffff] rounded-[12px] border border-[#e4dfea]")
		.child(Section().class(format!("bg-[{accent}] h-[6px] rounded-t-[12px]")))
		.child(
			Section()
				.class("px-[32px] pt-[28px] pb-[8px]")
				.child(masthead)
				.child(Heading(heading).class(
					"mt-[20px] mb-0 text-[22px] leading-[30px] font-semibold text-[#16111f]",
				)),
		)
		.child(
			Section()
				.class("px-[32px]")
				.child(Text(greeting).class("mt-[16px] mb-[8px] text-[14px] text-[#16111f]"))
				.child(Text(lead).class("mt-0 mb-[8px] text-[14px] leading-[22px] text-[#16111f]")),
		);

	if let Some(message) = email
		.message
		.as_deref()
		.filter(|text| !text.trim().is_empty())
	{
		// Email clients size a section to the full width, so the inset comes
		// from an outer section's padding rather than the box's margin.
		card = card.child(
			Section().class("px-[32px] py-[8px]").child(
				Section()
					.class("px-[16px] py-[8px] rounded-[10px] bg-[#f7f5fa]")
					.child(Fragment(paragraphs(message))),
			),
		);
	}

	card = card
		.child(
			Section().class("px-[32px] pt-[16px]").child(
				Section()
					.class("p-[20px] rounded-[10px] bg-[#f7f5fa]")
					.child(
						Text("Amount due")
							.class("m-0 text-[12px] uppercase tracking-[1px] text-[#6b6478]"),
					)
					.child(Text(summary.amount_due.clone()).class(format!(
						"mt-[4px] mb-[4px] text-[28px] leading-[34px] font-semibold text-[{accent}]"
					)))
					.child(
						Text(format!(
							"Due {} · Invoice {}",
							summary.due_date, summary.number
						))
						.class("m-0 text-[13px] text-[#6b6478]"),
					),
			),
		)
		.child(Section().class("px-[32px] pt-[20px] pb-[8px]").child(
			Button("View and download the invoice", &summary.view_url).class(format!(
				"bg-[{accent}] text-[{ink}] px-[20px] py-[12px] rounded-[8px] text-[14px] font-semibold"
			)),
		));

	if let Some(details) = email
		.payment_details
		.as_deref()
		.filter(|text| !text.trim().is_empty())
	{
		card =
			card.child(
				Section()
					.class("px-[32px] pt-[12px]")
					.child(Text("How to pay").class(
						"mt-[8px] mb-[4px] text-[12px] uppercase tracking-[1px] text-[#6b6478]",
					))
					.child(Fragment(paragraphs(details)))
					.child(
						Text(format!(
							"Please use {} as the payment reference.",
							summary.number
						))
						.class("mt-[4px] mb-0 text-[13px] text-[#6b6478]"),
					),
			);
	}

	if let Some(reply) = &email.reply_to {
		card = card.child(
			Section().class("px-[32px] pt-[12px]").child(
				Text("")
					.class("my-[8px] text-[13px] text-[#6b6478]")
					.child("Questions? Write to ")
					.child(
						Link(reply.trim(), format!("mailto:{}", reply.trim()))
							.class(format!("text-[{accent}]")),
					)
					.child("."),
			),
		);
	}

	let mut foot = Section()
		.class("px-[32px] pt-[8px] pb-[24px]")
		.child(Hr().class("my-[16px]"));
	if let Some(footer) = email
		.footer
		.as_deref()
		.filter(|text| !text.trim().is_empty())
	{
		foot =
			foot.child(Text(footer.trim()).class("m-0 text-[12px] leading-[18px] text-[#8a8496]"));
	}
	foot = foot.child(
		Text(format!("Sent by {business} with OpenBudget."))
			.class("mt-[4px] mb-0 text-[12px] text-[#8a8496]"),
	);
	card = card.child(foot);

	let document = Html()
		.child(Head().title(email.subject.clone()))
		.child(Preview(&email.preview))
		.child(
			Body()
				.class("bg-[#f6f5f9] font-sans py-[32px] px-[12px]")
				.child(card),
		);

	(email.subject.clone(), leptoskit_email::render(&document))
}

#[cfg(test)]
pub(crate) mod tests {
	use super::*;

	pub(crate) fn sample() -> InvoiceEmail {
		InvoiceEmail {
			kind_of_message: "invoice_email".into(),
			kind: Kind::Invoice,
			to: "accounts@customer.example".into(),
			reply_to: Some("hello@acme.example".into()),
			subject: "Invoice INV-0001 from Acme Studio".into(),
			preview: "£1,440.00 due on 31 Dec 2026.".into(),
			brand: Brand {
				name: "Acme Studio".into(),
				accent: "#7c3aed".into(),
				logo_url: Some("https://api.example/invoices/logo/abc".into()),
			},
			invoice: Summary {
				number: "INV-0001".into(),
				customer_name: "Customer <Co>".into(),
				total: "£1,440.00".into(),
				amount_due: "£1,440.00".into(),
				due_date: "31 Dec 2026".into(),
				late: false,
				view_url: "https://api.example/invoices/token.pdf".into(),
			},
			message: Some("Thanks for a great project.\nSee you in January.".into()),
			payment_details: Some("Sort code 00-00-00\nAccount 12345678".into()),
			footer: Some("Acme Studio Ltd · VAT number GB123456789".into()),
		}
	}

	#[test]
	fn renders_the_brand_amount_and_link() {
		let (subject, rendered) = render(&sample());

		assert_eq!(subject, "Invoice INV-0001 from Acme Studio");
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
		let (_, rendered) = render(&sample());

		assert!(!rendered.html.contains("Customer <Co>"));
		assert!(rendered.html.contains("Customer &lt;Co&gt;"));
	}

	#[test]
	fn words_reminders_by_whether_they_are_late() {
		let mut email = sample();
		email.kind = Kind::Reminder;
		let (_, soon) = render(&email);
		email.invoice.late = true;
		let (_, late) = render(&email);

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
}
