//! OpenBudget's letter: the look its own emails share.
//!
//! It is laid out like an envelope. The lockup is the return address, top
//! left, and a perforated stamp sits top right. What the stamp is worth is
//! how long the letter is good for: "15 min", "7 days". Each kind of email
//! has one spot colour, from `docs/branding.md`.
//!
//! Email clients drop what they do not know, so everything rests on table
//! cells, solid colours and borders. The striped edge falls back to a solid
//! band, the hand-drawn corners to plain ones, and the print shadows to none.
//! Outlook for Windows draws the same letter with square corners.

use leptoskit_email::prelude::*;
use openbudget_api::WEB_ORIGIN;

/// One colour in both appearances.
#[derive(Clone, Copy)]
pub(crate) struct Tone<'a> {
	pub day: &'a str,
	pub night: &'a str,
}

pub(crate) const fn tone(day: &'static str, night: &'static str) -> Tone<'static> {
	Tone { day, night }
}

impl Tone<'_> {
	pub(crate) fn text(self) -> String {
		format!("text-[{}] dark:text-[{}]", self.day, self.night)
	}

	pub(crate) fn fill(self) -> String {
		format!("bg-[{}] dark:bg-[{}]", self.day, self.night)
	}

	pub(crate) fn edge(self) -> String {
		format!("border-[{}] dark:border-[{}]", self.day, self.night)
	}

	fn shadow(self, offset: u8) -> String {
		format!(
			"shadow-[{offset}px_{offset}px_0_{}] dark:shadow-[{offset}px_{offset}px_0_{}]",
			self.day, self.night
		)
	}
}

const PAGE: Tone = tone("#FFF4DE", "#140F26");
const SHEET: Tone = tone("#FFFFFF", "#1F1838");
const INK: Tone = tone("#1A1233", "#FFF6E5");
const MUTED: Tone = tone("#5B4F7A", "#C0B6DD");
const SHADOW: Tone = tone("#1A1233", "#05030C");
/// Words on a spot colour are always the deep ink.
const ON_SPOT: Tone = tone("#1A1233", "#140F26");

/// The spot colour of one kind of email.
pub(crate) type Spot = Tone<'static>;

pub(crate) const SUNFLOWER: Spot = tone("#FFC400", "#FFC400");
pub(crate) const LILAC: Spot = tone("#A77BFF", "#A77BFF");
pub(crate) const SKY: Spot = tone("#5C8DFF", "#9FB2FF");
pub(crate) const TEAL: Spot = tone("#00C2A8", "#1FE0C4");
pub(crate) const TANGERINE: Spot = tone("#FF7A1F", "#FF7A1F");
pub(crate) const PINK: Spot = tone("#FF3D8B", "#FF5C9E");

const DISPLAY: &str =
	"ui-rounded,'SF Pro Rounded','Segoe UI',Roboto,'Helvetica Neue',Arial,sans-serif";
const TEXT: &str =
	"-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,'Helvetica Neue',Arial,sans-serif";

/// What Word, inside Outlook for Windows, uses instead: given a list that
/// starts with a font it does not have, it can fall back to Times New Roman.
const OUTLOOK_FONT: &str = "<!--[if mso]><style type=\"text/css\">body,table,td,h1,p,a,span{font-family:'Segoe UI',Arial,sans-serif !important;}</style><![endif]-->";

/// Touches for clients that know them. They have their own `<style>`, so a
/// client that discards a block it cannot read still keeps the engine's.
const TOUCHES: &str = ":root{color-scheme:light dark;supported-color-schemes:light dark;}\
	.ob-sheet{border-radius:18px 24px 16px 22px/22px 16px 24px 18px !important;}\
	.ob-rough{border-radius:255px 15px 225px 15px/15px 225px 15px 255px !important;}\
	.ob-code{-webkit-user-select:all;user-select:all;}";

/// The lockup's size on the page. The PNGs in `assets/` are twice this, and
/// carry the clear space `docs/branding.md` asks for: 8 px on every side.
const LOCKUP: (u16, u16) = (184, 52);

/// The lockup at the smallest size `docs/branding.md` allows, its art 140 px
/// wide, for a line at the foot of someone else's email.
pub(crate) const SMALL_LOCKUP: (u16, u16) = (153, 43);

/// A stamp's face: a value and its unit, such as `15` and `min`.
#[derive(Clone, Copy)]
pub(crate) struct Stamp<'a> {
	pub value: &'a str,
	pub unit: &'a str,
}

/// A letter before its body is folded in.
pub(crate) struct Letter<'a> {
	/// The title a browser or screen reader gives the email.
	pub subject: &'a str,
	/// The line an inbox shows after the subject.
	pub preview: &'a str,
	pub spot: Spot,
	pub stamp: Stamp<'a>,
	pub body: Vec<Element>,
	/// Why this person got it, under the sheet.
	pub why: Vec<Element>,
}

impl Letter<'_> {
	pub(crate) fn render(self) -> RenderedEmail {
		let sheet = Container()
			.class("max-w-[560px] border-2 rounded-[18px] overflow-hidden ob-sheet")
			.class(SHEET.fill())
			.class(INK.edge())
			.class(self.spot.shadow(6))
			.child(airmail(self.spot))
			.child(masthead(self.spot, self.stamp))
			.child(
				Section()
					.class("px-[28px] max-sm:px-[20px] pt-[4px] pb-[20px]")
					.children(self.body),
			);
		let foot = Container()
			.class("max-w-[560px] px-[8px] pt-[22px]")
			.children(self.why);
		let dark = format!(
			"@media (prefers-color-scheme: dark){{.ob-air{{background-image:{} !important;}}}}",
			stripes(self.spot.night, SHEET.night, INK.night)
		);

		leptoskit_email::render(&document(
			self.subject,
			self.preview,
			&dark,
			Body()
				.class("py-[24px] px-[12px]")
				.class(PAGE.fill())
				.style("font-family", TEXT)
				.child(sheet)
				.child(foot),
		))
	}
}

/// The parts every email's document needs around its `body`.
pub(crate) fn document(title: &str, preview: &str, css: &str, body: Element) -> Element {
	Html()
		.child(
			Head()
				.title(title)
				.child(Style(format!("{TOUCHES}{css}")))
				.child(RawHtml(OUTLOOK_FONT)),
		)
		.child(Preview(preview))
		.child(body)
}

/// The lockup for each appearance. Outlook for Windows has no dark version of
/// an email and shows both images of a pair, so it is only given the first.
pub(crate) fn lockup((width, height): (u16, u16)) -> Node {
	let image = |file: &str| {
		Img(format!("{WEB_ORIGIN}/assets/{file}"), "OpenBudget")
			.width(width.to_string())
			.height(height.to_string())
			.class("text-[20px] font-extrabold")
			.class(format!("leading-[{height}px]"))
			.class(INK.text())
			.style("font-family", DISPLAY)
			.style("width", format!("{width}px"))
			.style("height", format!("{height}px"))
			.skip_in_text()
	};
	Fragment([
		image("email-lockup.png").class("dark:hidden").into_node(),
		RawHtml("<!--[if !mso]><!-->"),
		image("email-lockup-night.png")
			.class("dark:block")
			.style("display", "none")
			.into_node(),
		RawHtml("<!--<![endif]-->"),
	])
}

/// The striped edge of an airmail envelope.
fn airmail(spot: Spot) -> Element {
	Section()
		.class("border-b ob-air")
		.class(spot.fill())
		.class(INK.edge())
		.style("border-bottom-width", "2px")
		.style("background-image", stripes(spot.day, SHEET.day, INK.day))
		.child(
			Element::new("div")
				.style("font-size", "1px")
				.style("line-height", "10px")
				.style("height", "10px")
				.child("\u{a0}"),
		)
		.skip_in_text()
}

/// Flat bands, never a blend: spot, paper, ink, paper.
fn stripes(spot: &str, paper: &str, ink: &str) -> String {
	format!(
		"repeating-linear-gradient(135deg,{spot} 0px,{spot} 14px,{paper} 14px,{paper} 21px,{ink} 21px,{ink} 35px,{paper} 35px,{paper} 42px)"
	)
}

fn masthead(spot: Spot, stamp: Stamp<'_>) -> Element {
	// The lockup brings 8 px of its own clear space, so its cell gives up as
	// much and Nest lines up with the words below.
	Row()
		.child(
			Column()
				.valign("top")
				.class("pl-[20px] max-sm:pl-[12px] pt-[14px] align-top")
				.child(lockup(LOCKUP)),
		)
		.child(
			Column()
				.valign("top")
				.width("104")
				.class("w-[104px] pr-[20px] max-sm:pr-[14px] pt-[16px] align-top")
				.child(perforated(spot, stamp)),
		)
}

/// A stamp whose perforations are its dotted border in the sheet's colour,
/// biting into the spot colour behind it. The words beside it already say
/// what it says, so it is silent to screen readers and in plain text.
fn perforated(spot: Spot, stamp: Stamp<'_>) -> Element {
	let size = match stamp.value.chars().count() {
		0..=2 => "text-[30px]",
		3..=5 => "text-[20px]",
		_ => "text-[16px]",
	};
	// A long unit gives up its spacing to stay clear of the perforations.
	let unit = if stamp.unit.chars().count() < 7 {
		"text-[11px] tracking-[1px]"
	} else {
		"text-[10px]"
	};
	let line = |text: &str, class: &str| {
		Text(text)
			.class("m-0 text-center font-extrabold")
			.class(class)
			.class(ON_SPOT.text())
			.style("font-family", DISPLAY)
	};
	snug([Column()
		.attr("bgcolor", spot.day)
		.attr("align", "center")
		.width("80")
		.class("w-[72px] py-[8px] border-4 border-dotted")
		.class(spot.fill())
		.class(SHEET.edge())
		.child(line(stamp.value, &format!("{size} leading-[32px]")))
		.child(line(
			stamp.unit,
			&format!("{unit} leading-[14px] uppercase"),
		))])
	.attr("align", "right")
	.attr("aria-hidden", "true")
	.skip_in_text()
}

/// One row of cells in a table no wider than they are. A border and a
/// background on a cell are drawn everywhere, Outlook for Windows included.
pub(crate) fn snug(cells: impl IntoIterator<Item = Element>) -> Element {
	Element::new("table")
		.attr("border", "0")
		.attr("cellpadding", "0")
		.attr("cellspacing", "0")
		.attr("role", "presentation")
		.style("border-collapse", "separate")
		.child(Element::new("tbody").child(Element::new("tr").children(cells)))
}

/// The one line that says what the email is about. Plain text leaves it out:
/// there, the subject has just said it.
pub(crate) fn headline(text: impl Into<String>) -> Element {
	Heading(text)
		.class("mt-[18px] mb-[12px] text-[28px] leading-[34px] max-sm:text-[25px] max-sm:leading-[31px] font-extrabold")
		.class(INK.text())
		.style("font-family", DISPLAY)
		.style("word-break", "break-word")
		.skip_in_text()
}

/// A paragraph.
pub(crate) fn say(text: impl Into<String>) -> Element {
	Text(text)
		.class("mt-0 mb-[14px] text-[16px] leading-[25px]")
		.class(INK.text())
		.style("word-break", "break-word")
}

/// A quieter paragraph, for what supports the point.
pub(crate) fn aside(text: impl Into<String>) -> Element {
	Text(text)
		.class("mt-0 mb-[10px] text-[14px] leading-[21px]")
		.class(MUTED.text())
		.style("word-break", "break-word")
}

/// A slip of paper holding the one thing to look at.
pub(crate) fn slip(children: impl IntoIterator<Item = Element>) -> Element {
	Section().class("pt-[6px] pb-[20px]").child(
		Section()
			.class("px-[18px] py-[16px] border-2 border-dashed rounded-[12px]")
			.class(PAGE.fill())
			.class(MUTED.edge())
			.children(children),
	)
}

/// A figure under the highlighter.
pub(crate) fn swiped(figure: impl Into<String>, spot: Spot) -> Element {
	Span(figure)
		.class("px-[10px] rounded-[6px] ob-rough")
		.class(spot.fill())
		.class(ON_SPOT.text())
}

/// A code to type or copy: one run of digits, so a double click or a long
/// press takes all of it and nothing else.
pub(crate) fn code(digits: &str, sentence: String, spot: Spot) -> Element {
	Text("")
		.class("m-0 text-center font-mono text-[38px] leading-[56px] max-sm:text-[34px] font-bold tracking-[6px]")
		.child(
			swiped(digits, spot)
				.class("pl-[16px] ob-code")
				.plain_text_as(sentence),
		)
}

/// The main action: a sticker with an ink edge and a hard print shadow.
pub(crate) fn sticker(label: &str, href: &str, spot: Spot) -> Element {
	action(
		label,
		href,
		Column()
			.attr("bgcolor", spot.day)
			.class("border-2 rounded-[14px] ob-rough")
			.class(spot.fill())
			.class(INK.edge())
			.class(SHADOW.shadow(4)),
		&format!(
			"px-[24px] py-[14px] text-[17px] font-extrabold {}",
			ON_SPOT.text()
		),
	)
}

/// A link that fills `face`, a cell which carries the button's colour and
/// edge, since Outlook for Windows draws neither on the link itself.
pub(crate) fn action(label: &str, href: &str, face: Element, class: &str) -> Element {
	Section()
		.class("pt-[4px] pb-[22px]")
		.child(snug([face.child(
			Button(label, href)
				.class(class)
				.style("font-family", DISPLAY),
		)]))
}

/// A button's address in words, for a client that blocks the button or a
/// person reading on another device. It breaks anywhere, so a long one never
/// widens the letter. Plain text already has it.
pub(crate) fn address(href: &str) -> Element {
	aside("Or paste this into your browser: ")
		.class("text-[12px] leading-[18px]")
		.child(
			Link(href, href)
				.class("underline")
				.class(MUTED.text())
				.style("word-break", "break-all"),
		)
		.skip_in_text()
}
