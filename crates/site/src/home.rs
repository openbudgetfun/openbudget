use crate::{APP, Page, desk, github};
use leptoskit_web::html::*;

type Download = (&'static str, &'static str, Option<&'static str>);
const DOWNLOADS: &[Download] = &[
	("appStore", "App Store", None),
	("googlePlay", "Google Play", None),
	("macOS", "macOS", None),
	("windows", "Windows", None),
	("linux", "Linux", None),
];

pub fn page() -> Page {
	Page {
		path: "/",
		title: "OpenBudget: envelope budgeting across currencies".into(),
		description: "Put every dollar, pound, euro and naira in an envelope. OpenBudget budgets across the currencies you hold, keeps your household and business books, and guides your taxes in the UK, US, Nigeria and Germany. Free to start and open source.",
		content: content(DOWNLOADS),
	}
}

fn content(downloads: &[Download]) -> HtmlElement {
	let pending = downloads.iter().any(|(_, _, url)| url.is_none());
	main()
		.id("main")
		.child(hero(stamps(downloads, pending)))
		.child(difference())
		.child(pricing())
		.child(questions(pending))
}

fn stamps(downloads: &[Download], pending: bool) -> HtmlElement {
	div()
		.class("downloads")
		.child(p().class("downloads-label").text(if pending {
			"Apps for every desk are on their way"
		} else {
			"Get the app"
		}))
		.child(
			ul().class("stamps")
				.children(downloads.iter().map(|&(platform, name, url)| {
					let (stamp, note) = match url {
						Some(url) => (a().attr("href", url).class("stamp"), "Download for"),
						None => (span().class("stamp is-soon"), "Coming soon"),
					};
					li().child(
						stamp
							.attr("data-platform", platform)
							.child(span().class("stamp-note").text(note))
							.child(span().class("stamp-name").text(name)),
					)
				})),
		)
}

fn hero(downloads: HtmlElement) -> HtmlElement {
	let title = h1()
		.id("hero-title")
		.class("hero-title")
		.text("Put every ")
		.child(
			span()
				.class("swap")
				.attr("data-word", "")
				.text(desk::CURRENCIES[0].word),
		)
		.text(" in an envelope.");
	let intro = "OpenBudget is envelope budgeting for money that lives in more than one currency, with your household and business books side by side and tax guidance for the UK, US, Nigeria and Germany.";
	let actions = div()
		.class("cta-row")
		.child(
			a().class("button button-ink")
				.attr("href", APP)
				.text("Open the web app")
				.child(RawHtml::trusted(include_str!("../art/button-arrow.svg"))),
		)
		.child(github("Read the code").class("button button-paper"));
	let note = p()
		.class("hand-note")
		.attr("aria-hidden", "true")
		.text("go on, fill one")
		.child(RawHtml::trusted(include_str!("../art/hand-arrow.svg")));
	section()
		.class("hero")
		.attr("aria-labelledby", "hero-title")
		.child(
			div()
				.class("hero-copy")
				.child(title)
				.child(p().class("lede").text(intro))
				.child(actions)
				.child(
					p().class("cta-note")
						.text("Free to start. Open source on GitHub."),
				)
				.child(downloads),
		)
		.child(div().class("hero-play").child(note).child(desk::view()))
}

fn heading(id: &str, text: &str) -> HtmlElement {
	div().class("section-head").child(
		h2().class("section-title")
			.id(id)
			.text(text)
			.child(RawHtml::trusted(include_str!("../art/underline.svg"))),
	)
}

fn difference() -> HtmlElement {
	let intro = "The envelope method has kept kitchen-table budgets honest for generations. OpenBudget keeps the method and fits it to money that crosses borders, businesses and tax years.";
	let features = FEATURES
		.iter()
		.enumerate()
		.map(|(index, &(name, description, art))| {
			li().class("ledger-entry")
				.attr("data-reveal", "")
				.child(
					span()
						.class("ledger-number")
						.attr("aria-hidden", "true")
						.text(format!("{:02}", index + 1)),
				)
				.child(
					div()
						.class("ledger-text")
						.child(h3().class("ledger-title").text(name))
						.child(p().text(description)),
				)
				.child(div().class("ledger-doodle").child(RawHtml::trusted(art)))
		});
	section()
		.id("different")
		.class("difference")
		.attr("aria-labelledby", "different-title")
		.child(
			heading("different-title", "Different where it counts")
				.child(p().class("section-lede").text(intro)),
		)
		.child(ol().class("ledger").children(features))
}

fn pricing() -> HtmlElement {
	let plan = || {
		article()
			.class("plan")
			.attr("data-reveal", "")
			.child(RawHtml::trusted(include_str!("../art/plan-flap.svg")))
	};
	let price = |amount: &str| {
		p().class("plan-price")
			.child(span().class("plan-amount").text(amount))
	};
	let benefits = |items: [&str; 4]| {
		ul().class("plan-benefits")
			.children(items.map(|item| li().text(item)))
	};
	let free = plan()
		.child(h3().class("plan-name").text("Free"))
		.child(price("$0"))
		.child(
			p().class("plan-summary")
				.text("Everything you need to budget."),
		)
		.child(benefits([
			"Envelope budgeting",
			"Accounts in more than twenty currencies, and your net worth",
			"Household and business books",
			"The web app on any device with a browser",
		]))
		.child(
			a().class("button button-paper")
				.attr("href", APP)
				.text("Open the web app"),
		);
	let plus = plan()
		.class("plan-sealed")
		.child(span().class("plan-seal"))
		.child(h3().class("plan-name").text("OpenBudget Plus"))
		.child(price("$20").child(span().class("plan-period").text("a month")))
		.child(
			p().class("plan-summary")
				.text("$5 of assistant usage included every month."),
		)
		.child(benefits([
			"Everything in Free",
			"Tax reports for the UK, US, Nigeria and Germany, built from your own transactions",
			"The assistant: ask questions about your money",
			"Bring your own agent: connect an OpenAI-compatible provider and use your own key",
		]))
		.child(
			p().class("plan-note")
				.text("Billed in US dollars. Cancel whenever you like."),
		)
		.child(
			a().class("button button-ink")
				.attr("href", APP)
				.text("Get Plus in the web app"),
		);
	section()
		.id("pricing")
		.class("pricing")
		.attr("aria-labelledby", "pricing-title")
		.child(heading(
			"pricing-title",
			"Start free. Add Plus when tax season comes.",
		))
		.child(div().class("plans").child(free).child(plus))
		.child(p().class("pricing-disclaimer").text(
			"Tax reports and the assistant offer guidance, not regulated financial or tax advice.",
		))
}

fn questions(pending: bool) -> HtmlElement {
	let answers = QUESTIONS
		.iter()
		.copied()
		.chain(pending.then_some(APPS_QUESTION));
	section()
		.id("questions")
		.class("questions")
		.attr("aria-labelledby", "questions-title")
		.child(heading("questions-title", "Questions, answered"))
		.child(
			div()
				.class("faq")
				.children(answers.map(|(question, answer)| {
					details()
						.class("faq-item")
						.child(
							summary()
								.class("faq-question")
								.child(span().text(question))
								.child(span().class("faq-mark").attr("aria-hidden", "true")),
						)
						.child(div().class("faq-answer").child(p().text(answer)))
				})),
		)
}

const FEATURES: &[(&str, &str, &str)] = &[
	(
		"Envelopes, not spreadsheets",
		"Split each payday into envelopes for rent, food and everything else, then move money between them whenever life changes. When an envelope is full, it is sealed.",
		include_str!("../art/envelopes.svg"),
	),
	(
		"Many currencies, one net worth",
		"Keep accounts in pounds, dollars, naira, euros and more side by side. Your net worth adds them up and shows which exchange rate it used and how fresh it is, so no value quietly rounds away.",
		include_str!("../art/currencies.svg"),
	),
	(
		"Your books and your business’s",
		"Run the household budget and a company’s double-entry books in one place, with a clean line between what is yours and what belongs to the business.",
		include_str!("../art/books.svg"),
	),
	(
		"Tax guidance for four countries",
		"Reports for the UK, US, Nigeria and Germany, built from your own transactions. They are guidance to prepare with and check with an adviser, not regulated tax advice.",
		include_str!("../art/tax.svg"),
	),
	(
		"An assistant, or bring your own agent",
		"Ask the built-in assistant about your money in plain words. Or give Claude Code, Codex or any MCP client a personal token: agents can read your budgets and propose changes, and nothing moves until you approve it.",
		include_str!("../art/assistant.svg"),
	),
	(
		"Open source, top to bottom",
		"The app, the server and this page are public on GitHub. Read how your money is handled, report a problem, or send a fix.",
		include_str!("../art/source.svg"),
	),
];
const QUESTIONS: &[(&str, &str)] = &[
	(
		"What is envelope budgeting?",
		"You give every bit of income a job by putting it in an envelope: rent, food, savings, fun. You spend from the envelopes, and when one runs low you move money over from another. Nothing gets spent twice, and nothing is left unplanned.",
	),
	(
		"Is OpenBudget really free?",
		"Yes. Budgeting, your accounts, net worth and books cost nothing. OpenBudget Plus adds tax reports and the assistant for $20 a month, billed in US dollars, and you can cancel whenever you like.",
	),
	(
		"Which currencies can I use?",
		"More than twenty, including pounds, dollars, euros, naira, yen, rupees, rand, cedis and bitcoin. Each account keeps its own currency, and when OpenBudget converts for your net worth it shows the rate it used and how old that rate is.",
	),
	(
		"Is the tax guidance professional advice?",
		"No. Tax reports and the assistant’s suggestions help you prepare and ask better questions, but they are not regulated financial or tax advice. Check important decisions with a qualified adviser.",
	),
	(
		"Can I connect my own AI agent?",
		"Yes. Create a personal access token in OpenBudget and point Claude Code, Codex or any other MCP client at it. Agents can read your budgets and tax reports and propose changes; nothing changes until you apply it.",
	),
	(
		"Where does my data live?",
		"On OpenBudget’s servers, so your budget is the same on every device. The code that stores and handles it is public, so you can read exactly what happens to it.",
	),
];
const APPS_QUESTION: (&str, &str) = (
	"When are the phone and desktop apps coming?",
	"Soon. The web app works today in any modern browser, phones included, and your account carries straight over to the apps when they arrive.",
);

#[test]
fn downloads_link_only_to_released_apps() {
	let pending = content(DOWNLOADS).to_html_string();
	assert_eq!(pending.matches("Coming soon").count(), DOWNLOADS.len());
	assert!(pending.contains(APPS_QUESTION.0));
	let live = content(&[("linux", "Linux", Some("https://example.test/linux"))]).to_html_string();
	assert!(live.contains(r#"<a href="https://example.test/linux" class="stamp""#));
	assert!(live.contains("Get the app"));
	assert!(!live.contains(APPS_QUESTION.0));
}
