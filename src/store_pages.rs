//! Server-rendered privacy, support and account-deletion pages.
//!
//! Store listings link to these pages, so they must render without
//! JavaScript, authentication or the app bundle. Each response carries its
//! own CSP nonce for the single inline stylesheet; everything else is static
//! HTML served by the root app router.

use std::fmt::Write as _;

#[path = "feature_disclosures.rs"]
mod disclosures;

/// The approved public support address for OpenBudget.
pub const SUPPORT_EMAIL: &str = "support@kickjump.co";

const UPDATED: &str = "21 December 2026";
const UPDATED_ISO: &str = "2026-12-21";
const REPOSITORY: &str = "https://github.com/openbudgetfun/openbudget";
const ISSUES: &str = "https://github.com/openbudgetfun/openbudget/issues";
const OPENCODE: &str = "https://opencode.ai";
const DELETE_SUBJECT: &str =
	"mailto:support@kickjump.co?subject=Delete%20my%20OpenBudget%20account";

/// A public policy or help page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorePage {
	Privacy,
	Support,
	DeleteAccount,
}

impl StorePage {
	/// The canonical path, without a trailing slash. `/account-deletion` is an
	/// alias and canonicalises to `/delete-account`.
	pub const fn path(self) -> &'static str {
		match self {
			Self::Privacy => "/privacy",
			Self::Support => "/support",
			Self::DeleteAccount => "/delete-account",
		}
	}

	/// The HTML document title.
	pub const fn title(self) -> &'static str {
		match self {
			Self::Privacy => "Privacy policy | OpenBudgetFun",
			Self::Support => "Support | OpenBudgetFun",
			Self::DeleteAccount => "Deleting your account | OpenBudgetFun",
		}
	}

	/// The visible page heading.
	pub const fn heading(self) -> &'static str {
		match self {
			Self::Privacy => "Privacy policy",
			Self::Support => "Support",
			Self::DeleteAccount => "Deleting your account",
		}
	}

	/// The meta description and search snippet.
	pub const fn description(self) -> &'static str {
		match self {
			Self::Privacy => {
				"What OpenBudgetFun (OpenBudget) collects, why, who it shares it with, and how to ask about your data."
			}
			Self::Support => {
				"Get help with OpenBudgetFun (OpenBudget): contact support, manage connected AI apps, or ask about account deletion."
			}
			Self::DeleteAccount => {
				"How to ask us to delete your OpenBudgetFun (OpenBudget) account and data in the app or by email, what to include, and what to discuss first."
			}
		}
	}

	/// The navigation label.
	pub const fn label(self) -> &'static str {
		match self {
			Self::Privacy => "Privacy",
			Self::Support => "Support",
			Self::DeleteAccount => "Delete account",
		}
	}
}

/// Every public path served by the store pages, including trailing-slash and
/// account-deletion alias variants.
pub const ROUTES: [(&str, StorePage); 8] = [
	("/privacy", StorePage::Privacy),
	("/privacy/", StorePage::Privacy),
	("/support", StorePage::Support),
	("/support/", StorePage::Support),
	("/delete-account", StorePage::DeleteAccount),
	("/delete-account/", StorePage::DeleteAccount),
	("/account-deletion", StorePage::DeleteAccount),
	("/account-deletion/", StorePage::DeleteAccount),
];

/// The Content-Security-Policy for a store page response. The page runs no
/// scripts, loads only same-origin fonts and its brand mark, and allows its
/// one inline stylesheet through the per-response nonce.
pub fn content_security_policy(nonce: &str) -> String {
	format!(
		"default-src 'none'; script-src 'none'; style-src 'nonce-{nonce}'; \
		 style-src-attr 'none'; img-src 'self'; font-src 'self'; connect-src 'none'; \
		 base-uri 'none'; form-action 'none'; frame-ancestors 'none'; object-src 'none'"
	)
}

/// Renders a complete HTML document for `page`, with `nonce` on the inline
/// stylesheet.
pub fn render(page: StorePage, nonce: &str) -> String {
	let (intro, sections) = content(page);
	let mut document = String::with_capacity(16_384);
	write!(
		&mut document,
		r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="{description}">
<meta name="color-scheme" content="light dark">
<meta name="theme-color" media="(prefers-color-scheme: light)" content="#fff4de">
<meta name="theme-color" media="(prefers-color-scheme: dark)" content="#140f26">
<link rel="canonical" href="{canonical}">
<link rel="icon" href="/assets/mark-small.svg" type="image/svg+xml">
<style nonce="{nonce}">{STYLE}</style>
</head>
<body>
<a class="skip" href="#main">Skip to content</a>
<header class="masthead">
<div class="wrap masthead-inner">
<a class="brand" href="/" aria-label="OpenBudget home"><img src="/assets/mark-small.svg" width="32" height="32" alt=""><span>OpenBudget</span></a>
<nav class="primary-nav" aria-label="Main">{primary_nav}</nav>
</div>
</header>
<main id="main" class="wrap">
<article class="sheet">
<header class="sheet-head">
<p class="kicker">OpenBudgetFun</p>
<h1>{heading}</h1>
<p class="updated">Last updated <time datetime="{UPDATED_ISO}">{UPDATED}</time></p>
</header>
{intro}
{toc}
{sections}
</article>
</main>
<footer class="site-footer">
<div class="wrap footer-inner">
<p class="footer-brand">OpenBudgetFun is operated by KickJump Limited.</p>
<nav aria-label="Footer">
<a href="/">OpenBudget home</a>
<a href="/privacy">Privacy</a>
<a href="/support">Support</a>
<a href="/delete-account">Delete account</a>
<a href="{REPOSITORY}" rel="noopener noreferrer">Source on GitHub</a>
</nav>
<p class="footer-small">© 2026 KickJump Limited · OpenBudgetFun. Questions? Email <a href="mailto:{SUPPORT_EMAIL}">{SUPPORT_EMAIL}</a>.</p>
</div>
</footer>
</body>
</html>
"##,
		title = page.title(),
		description = page.description(),
		canonical = page.path(),
		heading = page.heading(),
		primary_nav = primary_nav(page),
		intro = intro,
		toc = toc(&sections),
		sections = sections_html(&sections),
	)
	.expect("writing a store page to a String cannot fail");
	document
}

struct Section {
	id: &'static str,
	title: &'static str,
	body: String,
}

impl Section {
	fn new(id: &'static str, title: &'static str, blocks: &[String]) -> Self {
		Self {
			id,
			title,
			body: blocks.concat(),
		}
	}
}

fn primary_nav(current: StorePage) -> String {
	let mut nav = String::from(r#"<a href="/">Home</a>"#);
	for page in [
		StorePage::Privacy,
		StorePage::Support,
		StorePage::DeleteAccount,
	] {
		let current = if page == current {
			r#" aria-current="page""#
		} else {
			""
		};
		write!(
			&mut nav,
			r#"<a href="{}"{current}>{}</a>"#,
			page.path(),
			page.label()
		)
		.expect("writing navigation to a String cannot fail");
	}
	nav
}

fn toc(sections: &[Section]) -> String {
	let mut nav = String::from(
		r#"<nav class="toc" aria-labelledby="on-this-page"><h2 id="on-this-page">On this page</h2><ol>"#,
	);
	for section in sections {
		write!(
			&mut nav,
			r##"<li><a href="#{}">{}</a></li>"##,
			section.id, section.title
		)
		.expect("writing the table of contents to a String cannot fail");
	}
	nav.push_str("</ol></nav>");
	nav
}

fn sections_html(sections: &[Section]) -> String {
	let mut html = String::new();
	for section in sections {
		write!(
			&mut html,
			r#"<section id="{}" class="section"><h2>{}</h2>{}</section>"#,
			section.id, section.title, section.body
		)
		.expect("writing sections to a String cannot fail");
	}
	html
}

fn p(html: impl AsRef<str>) -> String {
	format!("<p>{}</p>", html.as_ref())
}

fn h3(text: &str) -> String {
	format!("<h3>{text}</h3>")
}

fn ul(items: &[String]) -> String {
	let mut list = String::from("<ul>");
	for item in items {
		write!(&mut list, "<li>{item}</li>").expect("writing a list item to a String cannot fail");
	}
	list.push_str("</ul>");
	list
}

fn li(html: impl AsRef<str>) -> String {
	html.as_ref().to_owned()
}

fn note(title: &str, blocks: &[String]) -> String {
	format!(
		r#"<aside class="note" aria-label="{title}"><p class="note-title">{title}</p>{}</aside>"#,
		blocks.concat()
	)
}

fn link(href: &str, label: &str) -> String {
	format!(r#"<a href="{href}">{label}</a>"#)
}

fn external(href: &str, label: &str) -> String {
	format!(r#"<a href="{href}" rel="noopener noreferrer">{label}</a>"#)
}

fn email_link() -> String {
	format!(r#"<a href="mailto:{SUPPORT_EMAIL}">{SUPPORT_EMAIL}</a>"#)
}

fn email_button(label: &str) -> String {
	format!(r#"<a class="button" href="mailto:{SUPPORT_EMAIL}">{label}</a>"#)
}

fn delete_email_button(label: &str) -> String {
	format!(r#"<a class="button" href="{DELETE_SUBJECT}">{label}</a>"#)
}

fn content(page: StorePage) -> (String, Vec<Section>) {
	match page {
		StorePage::Privacy => privacy(),
		StorePage::Support => support(),
		StorePage::DeleteAccount => delete_account(),
	}
}

fn privacy() -> (String, Vec<Section>) {
	let intro = [
		p("OpenBudgetFun is the budgeting, bookkeeping and tax-preparation app, operated by KickJump Limited. OpenBudget is its product shorthand. This policy explains what we collect when you use OpenBudgetFun, why we collect it, who receives it, and the choices you have."),
		p("In short: we store what you enter so your budgets are there for you, we do not sell your data or show ads, and we share data only with the providers that help us run OpenBudgetFun or that you choose to connect."),
		p(format!(
			"OpenBudgetFun’s code is {}. You can check how the app and backend handle data for yourself.",
			external(REPOSITORY, "open source")
		)),
	]
	.concat();
	let sections = vec![
		Section::new(
			"what-we-collect",
			"What we collect",
			&[
				h3("Your account"),
				ul(&[
					li(
						"Your email address, and a one-way hash of your password if you sign in with email. We never store your password itself.",
					),
					li(
						"If you use Google or Apple sign-in when it is offered, the account identifier that provider gives us, your email address, and your name if you choose to share it.",
					),
					li(
						"Sign-in and session records, your display and privacy preferences, and the budgets you create or join.",
					),
				]),
				h3("What you put into OpenBudget"),
				ul(&[
					li(
						"Budget details such as name, kind, country, currency, time zone, fiscal year and accounting mode.",
					),
					li(
						"Accounts, balances, categories, envelopes, monthly budgets, goals, payees, transactions, transfers, recurring items, rules and change history.",
					),
					li(
						"Double-entry books, journals, invoices and their delivery records (which can include your customers’ names, email addresses, addresses and tax numbers), invoice profiles and logos, receipts, and other documents or images you upload or ask OpenBudget to read.",
					),
					li(
						"Tax profile answers, tax categories and the reports generated from them. The tax profile does not ask for a tax identification or social security number.",
					),
					li(
						"Planning preferences, what-if scenarios, goals, fines and fees notices, spending-cut targets, project forecasts, saved purchase comparisons, and the files and records of any data import.",
					),
					li(
						"Standard Money guide conversations, suggested changes and their status, saved views, and usage records.",
					),
				]),
				h3("Connected AI apps"),
				ul(&[li(
					"If you connect an AI app such as Claude, ChatGPT or Gemini over MCP, we store the app’s name, the access level you grant, and when it was used or revoked. OpenBudget access tokens are stored as one-way hashes; the app receives the token once when it is created.",
				)]),
				h3("Email and technical data"),
				ul(&[
					li(
						"Emails OpenBudget sends you, such as registration and password-reset codes and any invoice or reminder emails you ask it to send.",
					),
					li(
						"Basic technical data needed to serve requests and deliver email, which our hosting and email providers may log under their own policies.",
					),
				]),
				h3("Linked bank accounts"),
				p(disclosures::BANKS),
				p(disclosures::MONZO),
				p(disclosures::TOKENS),
				p(disclosures::DISCONNECT),
				h3("Crypto wallets"),
				p(disclosures::WALLETS),
				h3("Paid plans"),
				p(disclosures::PLANS),
				h3("Money guide and Privacy mode"),
				p(disclosures::GUIDE),
				p(disclosures::PRIVATE),
				p(disclosures::VISIBLE),
			],
		),
		Section::new(
			"how-we-use-it",
			"How we use it",
			&[
				ul(&[
					li(
						"To run OpenBudgetFun: store and sync your data, calculate balances, budgets, plans, reports and tax figures, and show them back to you.",
					),
					li(
						"To create your account, sign you in, keep it secure, and send verification and password-reset codes.",
					),
					li("To read receipts and documents you submit when you use the reader."),
					li(
						"To send invoice and reminder emails you ask OpenBudget to send, and to deliver data to AI apps you connect.",
					),
					li(
						"To answer your support and privacy requests, find and fix faults, keep the service safe, and meet legal obligations.",
					),
				]),
				p(
					"We do not sell your data or show ads, and the app contains no advertising or third-party analytics trackers.",
				),
			],
		),
		Section::new(
			"who-we-share-it-with",
			"Who we share it with",
			&[
				p(
					"We share data only with the providers that help us run OpenBudgetFun, only what each needs, and only to do that job:",
				),
				ul(&[
					li(
						"Our hosting and database provider, which hosts OpenBudgetFun and stores your data.",
					),
					li(
						"Our email delivery provider, which sends verification and password-reset codes and the invoice or reminder emails you ask OpenBudget to send.",
					),
					li(
						"Google or Apple, when you choose to sign in with Google or Apple where that option is offered. They receive the sign-in request and give us the account identifier, email address and, if you share it, your name.",
					),
					li(disclosures::WALLET_PROVIDERS),
					li(disclosures::PRICES),
					li(disclosures::BILLING),
					li(format!(
						"{} (opencode.ai), when you use the AI reader to read a receipt, document or sentence. The text, image or PDF you submit, together with the currency, locale, date and the names of your accounts and categories that OpenBudget includes so the result can be matched to your budget, is sent to OpenCode Zen for processing.",
						external(OPENCODE, "OpenCode Zen")
					)),
					li(
						"AI apps you connect through MCP, such as Claude, ChatGPT or Gemini. They receive the budget data you allow them to read and can make the changes your access level permits. You can disconnect them at any time.",
					),
					li(
						"People you share a budget with. Members of a shared budget can see and change its data according to the role they have been given.",
					),
				]),
				p(
					"We may also disclose data if the law requires it, or as part of a merger or sale of the service. If that happens, this policy continues to apply to the data.",
				),
			],
		),
		Section::new(
			"keeping-it-and-deleting-it",
			"Keeping it and deleting it",
			&[
				p(
					"We keep your data while your account is open so your budgets are there when you come back.",
				),
				p(disclosures::SHARED_HISTORY),
				p(format!(
					"You can ask us to delete your account and its data in More or Your budgets by choosing Delete my OpenBudget account, then Send deletion request. This sends your account ID to support for manual review. You can also email {} from the address on your account. We review each request and verify your identity before taking any action. Sending an email does not delete anything by itself.",
					email_link()
				)),
				p(format!(
					"{} explains how to ask, the data a request can cover, and the shared-budget and retention questions to discuss with us first.",
					link("/delete-account", "Deleting your account")
				)),
				p(
					"Some records may need to be kept, for example where the law requires it, and our hosting and email providers may keep technical and delivery logs under their own policies. We cannot promise a specific deletion date or promise how copies in backups are handled; raise these in your email and we will discuss them with you.",
				),
			],
		),
		Section::new(
			"your-choices-and-rights",
			"Your choices",
			&[ul(&[
				li("See and check your data: view it in the app, or email us to ask for a copy."),
				li("Correct it: edit or delete entries in your budgets at any time."),
				li(
					"Disconnect AI apps: open your budget, go to Your AI (under More on a phone), and choose Tear up on the app’s letter.",
				),
				li(format!(
					"Ask about deletion: email {} from the address on your account. See {} for what to include.",
					email_link(),
					link("/delete-account", "Deleting your account")
				)),
			])],
		),
		Section::new(
			"security",
			"Security",
			&[
				p(
					"Data travels between the app and our servers over encrypted connections. Passwords are stored as one-way hashes, and OpenBudget access tokens are stored only as one-way hashes.",
				),
				p(
					"No system is perfectly secure. If we learn of a breach that affects your data, we will tell you.",
				),
				p("These policy pages are plain HTML with no scripts, analytics or cookies."),
			],
		),
		Section::new(
			"where-your-data-is-processed",
			"Where your data is processed",
			&[p(
				"OpenBudgetFun and the providers listed above may process your data in the countries where they operate, including outside your own country.",
			)],
		),
		Section::new(
			"children",
			"Children",
			&[p(format!(
				"OpenBudgetFun is not intended for children, and we do not knowingly collect personal data from children. If you believe a child has given us data, email {} and we will review it.",
				email_link()
			))],
		),
		Section::new(
			"changes-and-contact",
			"Changes and contact",
			&[
				p(
					"If we change this policy, we will update the date at the top and publish the new version on this page.",
				),
				p(format!(
					"Questions or requests: {}. OpenBudgetFun is operated by KickJump Limited.",
					email_link()
				)),
			],
		),
	];
	(intro, sections)
}

fn support() -> (String, Vec<Section>) {
	let intro = [
		p(format!(
			"OpenBudgetFun is the budgeting, bookkeeping and tax-preparation app (OpenBudget for short), operated by KickJump Limited. Need a hand, found a bug, or want to suggest something? Email {}. Write from the address on your OpenBudgetFun account when your question is about that account, so we can find it and help you safely.",
			email_link()
		)),
		format!(r#"<div class="actions">{}</div>"#, email_button("Email support")),
	]
	.concat();
	let sections = vec![
		Section::new(
			"contact",
			"Contact us",
			&[
				p(format!(
					"Email {}. Tell us what you were doing, what you expected and what happened instead. A screenshot can help; hide amounts, names and anything else you do not want to share.",
					email_link()
				)),
				note(
					"Keep secrets out of email",
					&[p(
						"Please do not email your password, verification or reset codes, sign-in links, access tokens, API keys, card or bank details, or wallet recovery phrases. We will never ask for your password or a sign-in code by email.",
					)],
				),
			],
		),
		Section::new(
			"signing-in",
			"Signing in",
			&[
				p(
					"You can sign in with your email and password, or with Google or Apple when those buttons appear on the sign-in screen.",
				),
				p(
					"If you forgot your password, use Forgot your password? on the sign-in screen. If you still cannot get in, email us from the address on the account. Do not send your password or any code.",
				),
			],
		),
		Section::new(
			"connected-ai-apps",
			"Connected AI apps",
			&[
				p(
					"To see or disconnect an AI app such as Claude, ChatGPT or Gemini, open your budget and go to Your AI (under More on a phone). Each app has a letter. Choose Tear up on a letter to disconnect that app.",
				),
				p(
					"Disconnecting stops that app from using OpenBudgetFun. Each app can do only what you allowed when you connected it.",
				),
			],
		),
		Section::new(
			"delete-your-account",
			"Delete your account or data",
			&[
				p(format!(
					"In More or Your budgets, choose Delete my OpenBudget account, then Send deletion request. Alternatively, email {} from the address on your account to ask for your account and data to be deleted. We review each request and verify your identity before taking any action; sending an email does not delete anything by itself.",
					email_link()
				)),
				p(format!(
					"See {} for what to include, the data a request can cover, and the shared-budget and retention questions to raise first. You can also edit or delete entries in your budgets in the app, or email us to ask for a copy of your data.",
					link("/delete-account", "Deleting your account")
				)),
			],
		),
		Section::new(
			"privacy",
			"Privacy",
			&[p(format!(
				"Our {} explains what we collect, why, who we share it with and the choices you have.",
				link("/privacy", "privacy policy")
			))],
		),
		Section::new(
			"optional-features",
			"Bank accounts, wallets and paid plans",
			&[
				p(disclosures::AVAILABILITY),
				p(disclosures::DISCONNECT),
				p(disclosures::PRIVATE_HELP),
			],
		),
		Section::new(
			"bugs-and-ideas",
			"Report a bug or suggest an idea",
			&[
				p(format!(
					"OpenBudgetFun is {}. You can report bugs and suggest features on {}. Public issues are visible to everyone, so leave out amounts, account names, email addresses and anything else personal; email us instead if a bug needs them.",
					external(REPOSITORY, "open source"),
					external(ISSUES, "GitHub")
				)),
				p(
					"If you think you found a security problem, email us with a short description and how to reproduce it. Please do not open a public issue, and do not include passwords, tokens or live account data.",
				),
			],
		),
		Section::new(
			"guidance-not-advice",
			"Guidance, not advice",
			&[p(
				"Tax reports, spending reviews and the Money guide are general guidance based on what you entered, not professional financial, investment, legal or tax advice. They can be wrong or out of date, so check important decisions with a qualified adviser.",
			)],
		),
	];
	(intro, sections)
}

fn delete_account() -> (String, Vec<Section>) {
	let intro = [
		p("OpenBudgetFun is the budgeting, bookkeeping and tax-preparation app (OpenBudget for short), operated by KickJump Limited."),
		p("You can ask us to delete your OpenBudget account and its data in the app or by email. Email alone does not delete anything: we review every request and verify your identity before taking any action. Deletion cannot be undone, so ask us for a copy of anything you want to keep first."),
		note(
			"Request deletion in the app or by email",
			&[p(format!(
				"In More or Your budgets, choose Delete my OpenBudget account, then Send deletion request. The app sends your account ID to support for manual review. If you cannot use the app or your version lacks this option, send your request from the email address on your OpenBudget account to {}.",
				email_link()
			))],
		),
	]
	.concat();
	let sections = vec![
		Section::new(
			"how-to-ask",
			"How to ask by email and verify",
			&[
				p(format!(
					"Email {} from the email address on your OpenBudget account.",
					email_link()
				)),
				format!(
					r#"<div class="actions">{}</div>"#,
					delete_email_button("Email us to delete your account")
				),
				p(
					"The button opens a new email with the subject “Delete my OpenBudget account” already filled in. You can also write to support@kickjump.co yourself from that address.",
				),
				p(
					"We review the request and verify your identity before taking any action. Sending an email does not delete your account or data by itself. If you can no longer access the email address on the account, tell us in your email; we will tell you what verification is possible.",
				),
			],
		),
		Section::new(
			"what-to-send",
			"What to send, and what not to",
			&[
				p(
					"Tell us the email address on the account and that you want the account and its data deleted. If you own or share a budget with other people, tell us what you want to happen to it.",
				),
				note(
					"Keep secrets out of email",
					&[p(
						"Do not email your password, verification or reset codes, sign-in links, access tokens, API keys, card or bank details, or wallet recovery phrases. We will never ask for your password or a sign-in code by email. Do not send them even if an email asks for them.",
					)],
				),
			],
		),
		Section::new(
			"what-is-deleted",
			"What a request can cover",
			&[
				p(
					"Tell us what you want deleted. Data connected to your OpenBudget account can include:",
				),
				ul(&[
					li("Your account: sign-in details, sign-in methods, sessions and preferences."),
					li(
						"Budgets you own, with their accounts, balances, categories, envelopes, monthly budgets, goals, payees, transactions, transfers, recurring items, rules and change history.",
					),
					li(
						"Tax profiles, tax categories, reports, planning preferences, what-if scenarios, fines and fees notices, spending-cut targets, project forecasts and saved purchase comparisons.",
					),
					li(
						"Books, journals, period locks, invoices, invoice profiles and delivery records, receipts, uploaded documents and stored files.",
					),
					li("Files and records from data imports."),
					li(
						"Bank connections, wallet addresses, imported activity and subscription records.",
					),
					li(
						"Money guide conversations, messages, suggested changes, saved views, usage records, and connected AI app access and tokens.",
					),
				]),
				p("The scope is part of what we review with you before any action is taken."),
				p(
					"A deletion request does not cancel a subscription. Cancel it separately with the store or through the card billing portal. Payment providers may retain their own purchase records. Public blockchain records remain public.",
				),
			],
		),
		Section::new(
			"shared-budgets",
			"Shared budgets",
			&[
				p(
					"A deletion request does not by itself delete a shared budget, remove other members’ data, or transfer ownership. Tell us what you want to happen to budgets you own so we can discuss the options with you.",
				),
				p(disclosures::SHARED_HISTORY),
			],
		),
		Section::new(
			"what-is-kept",
			"What may be kept, and limits",
			&[
				p(
					"We cannot promise a specific deletion date, and we cannot promise that every copy is removed. Some records may need to be kept, for example where the law requires it, and our hosting and email providers may hold technical and delivery logs under their own policies. Backups are another limit: ask us about them in your email and we will discuss what can be done.",
				),
				p(format!(
					"Our {} explains how we handle data in more detail.",
					link("/privacy", "privacy policy")
				)),
			],
		),
		Section::new(
			"before-you-delete",
			"Before you delete",
			&[
				ul(&[
					li(
						"If deletion goes ahead, it cannot be undone. If you want a copy of your data, ask us before you confirm anything.",
					),
					li(
						"If you connect AI apps, you can disconnect them yourself: open your budget, go to Your AI (under More on a phone), and choose Tear up on the app’s letter. Tell us in your deletion request if you want connected AI apps included.",
					),
				]),
				p(format!(
					"Questions before you decide? Email {}.",
					email_link()
				)),
			],
		),
	];
	(intro, sections)
}

const STYLE: &str = r##"@font-face{font-family:"OpenBudget Text";src:url("/fonts/SkribbleNoto-Regular.latin.woff2") format("woff2");font-weight:400;font-style:normal;font-display:swap}
@font-face{font-family:"OpenBudget Text";src:url("/fonts/SkribbleLinearPlayful-Bold.latin.woff2") format("woff2");font-weight:700;font-style:normal;font-display:swap}
:root{color-scheme:light dark;--paper:#fff4de;--sheet:#ffffff;--ink:#1a1233;--muted:#5b4f7a;--line:#e8d9bc;--link:#b8005a;--focus:#2f45e0;--pink:#ff3d8b;--shadow:#1a1233;--on-spot:#1a1233;--font:"OpenBudget Text",ui-sans-serif,system-ui,-apple-system,"Segoe UI",sans-serif}
@media (prefers-color-scheme:dark){:root{--paper:#140f26;--sheet:#1f1838;--ink:#fff6e5;--muted:#c0b6dd;--line:#3d3360;--link:#ff8dba;--focus:#9fb2ff;--pink:#ff5c9e;--shadow:#05030c;--on-spot:#140f26}}
*,*::before,*::after{box-sizing:border-box}
html{-webkit-text-size-adjust:100%;text-size-adjust:100%}
@media (prefers-reduced-motion:no-preference){html{scroll-behavior:smooth}}
body{margin:0;min-height:100vh;display:flex;flex-direction:column;background:var(--paper);color:var(--ink);font:400 1.0625rem/1.65 var(--font);font-synthesis:none;text-rendering:optimizeLegibility;-webkit-font-smoothing:antialiased;overflow-wrap:break-word}
.wrap{width:100%;max-width:48rem;margin-inline:auto;padding-inline:clamp(1rem,4vw,2rem)}
a{color:var(--link);text-decoration-thickness:2px;text-underline-offset:.18em}
a:hover{text-decoration-thickness:3px}
:focus-visible{outline:3px solid var(--focus);outline-offset:3px}
.skip{position:absolute;left:1rem;top:-5rem;z-index:10;padding:.65rem 1rem;border-radius:8px;background:var(--ink);color:var(--paper);font-weight:700;text-decoration:none}
.skip:focus{top:.75rem}
.masthead{padding-block:1rem}
.masthead-inner{display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:.5rem 1.25rem;max-width:60rem}
.brand{display:inline-flex;align-items:center;gap:.55rem;border-radius:6px;color:var(--ink);font-size:1.25rem;font-weight:700;letter-spacing:-.01em;line-height:1;text-decoration:none}
.brand img{display:block;width:32px;height:32px}
.primary-nav{display:flex;flex-wrap:wrap;align-items:center;gap:.15rem}
.primary-nav a{padding:.45rem .6rem;border-radius:999px;color:var(--muted);font-size:.95rem;font-weight:700;line-height:1.2;text-decoration:none}
.primary-nav a:hover{color:var(--ink);background:var(--sheet)}
.primary-nav a[aria-current="page"]{color:var(--ink);background:var(--sheet);box-shadow:inset 0 0 0 1.5px var(--line)}
main{flex:1;padding-block:clamp(.75rem,2.5vw,2rem) clamp(2.5rem,6vw,4.5rem)}
.sheet{padding:clamp(1.25rem,4vw,2.75rem);border:2px solid var(--ink);border-radius:18px 24px 16px 22px/22px 16px 24px 18px;background:var(--sheet);box-shadow:6px 6px 0 var(--shadow)}
.kicker{margin:0 0 .45rem;color:var(--link);font-size:.78rem;font-weight:700;letter-spacing:.12em;text-transform:uppercase}
h1{margin:0;font-size:clamp(2rem,1.35rem + 2.8vw,3rem);font-weight:700;letter-spacing:-.02em;line-height:1.05;text-wrap:balance}
.updated{margin:.85rem 0 0;color:var(--muted);font-size:.9rem}
.updated time{font-weight:700}
p{margin:0 0 1rem}
.sheet>p:last-child,.section>:last-child,.note>:last-child{margin-bottom:0}
p,li{text-wrap:pretty}
.toc{margin:1.75rem 0 .25rem;padding:1rem 1.25rem;border:2px dashed var(--line);border-radius:14px}
.toc h2{margin:0 0 .45rem;color:var(--muted);font-size:.78rem;letter-spacing:.1em;text-transform:uppercase}
.toc ol{margin:0;padding-left:1.4em;columns:2;column-gap:2rem}
.toc li{margin:.18rem 0;break-inside:avoid}
.toc a{color:var(--ink);text-decoration-color:var(--link)}
.toc a:hover{text-decoration-color:var(--ink)}
.section{margin-top:1.85rem;padding-top:1.85rem;border-top:2px dashed var(--line);scroll-margin-top:1.25rem}
h2{margin:0 0 .65rem;font-size:clamp(1.35rem,1.15rem + .8vw,1.65rem);font-weight:700;letter-spacing:-.01em;line-height:1.2;text-wrap:balance}
h3{margin:1.35rem 0 .4rem;font-size:1.05rem;font-weight:700;line-height:1.3}
h3:first-child{margin-top:0}
ul{margin:0 0 1rem;padding-left:1.3rem}
li{margin:.4rem 0}
li::marker{color:var(--link)}
.note{margin:1.35rem 0;padding:.95rem 1.1rem;border:2px solid var(--line);border-left:6px solid var(--pink);border-radius:10px;background:var(--paper)}
.note-title{margin:0 0 .45rem;font-weight:700}
.actions{display:flex;flex-wrap:wrap;align-items:center;gap:.85rem 1rem;margin:1.25rem 0}
.button{display:inline-flex;align-items:center;justify-content:center;max-width:100%;min-height:48px;padding:.8rem 1.25rem;border:2.5px solid var(--ink);border-radius:14px 18px 12px 16px/16px 12px 18px 14px;background:var(--pink);color:var(--on-spot);font-size:1rem;font-weight:700;line-height:1.25;text-align:center;text-decoration:none;box-shadow:4px 4px 0 var(--shadow);transition:transform .18s ease,box-shadow .18s ease}
.button:hover{transform:translate(-1px,-2px);box-shadow:6px 6px 0 var(--shadow)}
.button:active{transform:translate(3px,3px);box-shadow:0 0 0 transparent;transition-duration:.06s}
.site-footer{margin-top:auto;padding-block:1.5rem 2rem;border-top:2px solid var(--line);color:var(--muted);font-size:.9rem}
.footer-inner{display:grid;gap:.7rem;max-width:60rem}
.footer-brand{margin:0;color:var(--ink);font-weight:700}
.site-footer nav{display:flex;flex-wrap:wrap;gap:.3rem 1.1rem}
.site-footer a{color:var(--muted);text-decoration-color:var(--muted)}
.site-footer a:hover{color:var(--ink)}
.footer-small{margin:0}
@media (max-width:36em){.toc ol{columns:1}.primary-nav a{padding-inline:.45rem}}
@media (prefers-reduced-motion:reduce){.button{transition:none}.button:hover,.button:active{transform:none}}
@media print{body{display:block;background:#fff;color:#000;font-size:11pt}.wrap{max-width:none;padding:0}.skip,.primary-nav,.toc,.actions,.site-footer nav{display:none}.sheet{padding:0;border:0;border-radius:0;box-shadow:none}a{color:#000}.section{border-top-color:#ccc}.site-footer{border-top-color:#ccc;color:#000}}"##;

#[cfg(test)]
mod tests {
	use super::*;

	const UNSUPPORTED_PROMISES: &[&str] = &[
		"this server",
		"switched on",
		"rotated out",
		"backups are removed",
		"copies in backups are removed",
		"within 30 days",
		"30 days",
		"six to ten years",
		"we will respond within one month",
		"Settings, Account settings",
		"Delete account and confirm",
		"Delete my account”",
		"confirm the request before we delete anything",
		"removed from our active systems",
		"we will delete",
		"automatically",
		"immediately",
		"at once",
		"will not treat you differently",
		"under data protection law",
		"international transfers",
		"relevant authorities",
		"we will reply",
		"once we have confirmed",
	];

	#[test]
	fn routes_cover_canonical_trailing_slash_and_alias_paths() {
		let mut paths: Vec<_> = ROUTES.iter().map(|(path, _)| *path).collect();
		paths.sort_unstable();
		assert_eq!(
			paths,
			[
				"/account-deletion",
				"/account-deletion/",
				"/delete-account",
				"/delete-account/",
				"/privacy",
				"/privacy/",
				"/support",
				"/support/",
			]
		);
		assert_eq!(StorePage::DeleteAccount.path(), "/delete-account");
		assert_eq!(
			ROUTES
				.iter()
				.filter(|(_, page)| *page == StorePage::DeleteAccount)
				.count(),
			4
		);
	}

	#[test]
	fn every_page_renders_accessible_no_script_html_with_working_links() {
		for page in [
			StorePage::Privacy,
			StorePage::Support,
			StorePage::DeleteAccount,
		] {
			let html = render(page, "test-nonce");
			assert!(html.starts_with("<!DOCTYPE html>\n<html lang=\"en\">"));
			assert!(html.contains(&format!("<title>{}</title>", page.title())));
			assert!(html.contains(&format!("<h1>{}</h1>", page.heading())));
			assert!(html.contains(r#"<link rel="canonical" href=""#));
			assert!(html.contains(&format!(r#"href="{}""#, page.path())));
			assert!(html.contains(r#"<style nonce="test-nonce">"#));
			assert!(!html.contains("<script"));
			assert!(!html.contains(" style="));
			assert!(!html.contains("onclick="));
			assert!(html.contains(r##"<a class="skip" href="#main">Skip to content</a>"##));
			assert!(html.contains(r#"<main id="main""#));
			assert!(html.contains(r#"aria-labelledby="on-this-page""#));
			assert!(html.contains(r#"<nav class="primary-nav" aria-label="Main">"#));
			assert!(html.contains(&format!(r#"aria-current="page">{}<"#, page.label())));
			for target in ["/", "/privacy", "/support", "/delete-account"] {
				assert!(
					html.contains(&format!(r#"href="{target}""#)),
					"{target} in {page:?}"
				);
			}
			assert!(html.contains(REPOSITORY));
			assert!(html.contains("KickJump Limited"));
			assert!(html.contains("OpenBudgetFun"));
			assert!(html.contains("support@kickjump.co"));
			assert!(!html.contains("@openbudget."));
			assert!(page.title().ends_with("| OpenBudgetFun"));
			assert!(!page.title().ends_with("| OpenBudget"));
			assert!(html.contains(r#"<p class="kicker">OpenBudgetFun</p>"#));
			assert!(html.contains("OpenBudgetFun is the"));
			for unsupported in UNSUPPORTED_PROMISES {
				assert!(
					!html.contains(unsupported),
					"{page:?} still says {unsupported:?}"
				);
			}
			// Every table-of-contents target names a real section, once.
			let ids: Vec<_> = html
				.match_indices(r#"<section id=""#)
				.map(|(index, _)| {
					let rest = &html[index + r#"<section id=""#.len()..];
					rest.split('"').next().unwrap()
				})
				.collect();
			assert!(ids.len() >= 6, "{page:?} has too few sections");
			for id in &ids {
				assert_eq!(
					html.matches(&format!(r##"href="#{id}""##)).count(),
					1,
					"{id}"
				);
				assert_eq!(html.matches(&format!(r#"id="{id}""#)).count(), 1, "{id}");
			}
		}
	}

	#[test]
	fn delete_account_alias_renders_the_same_canonical_page() {
		let canonical = render(StorePage::DeleteAccount, "nonce");
		let alias: StorePage = ROUTES
			.iter()
			.find_map(|(path, page)| (*path == "/account-deletion/").then_some(*page))
			.unwrap();
		assert_eq!(render(alias, "nonce"), canonical);
		assert!(canonical.contains(r#"<link rel="canonical" href="/delete-account">"#));
		assert!(canonical.contains(
			"In More or Your budgets, choose Delete my OpenBudget account, then Send deletion request."
		));
		assert!(canonical.contains(DELETE_SUBJECT));
		assert!(canonical.contains(
			"The button opens a new email with the subject “Delete my OpenBudget account”"
		));
		assert!(
			canonical.contains(
				"We review the request and verify your identity before taking any action."
			)
		);
		assert!(
			canonical.contains("Sending an email does not delete your account or data by itself.")
		);
		assert!(canonical.contains("from the email address on your OpenBudget account"));
		assert!(canonical.contains("Keep secrets out of email"));
		assert!(canonical.contains("Shared budgets"));
		assert!(canonical.contains("What a request can cover"));
		assert!(canonical.contains("What may be kept, and limits"));
		assert!(canonical.contains("Email alone does not delete anything"));
		assert!(canonical.contains("We cannot promise a specific deletion date"));
		assert!(canonical.contains("Backups are another limit"));
		for obsolete in [
			"30 days",
			"six to ten years",
			"Settings, Account settings",
			"also removes its access tokens",
			"reply to tell you when it is done",
		] {
			assert!(!canonical.contains(obsolete), "{obsolete}");
		}
	}

	#[test]
	fn privacy_matches_the_current_native_backend() {
		let html = render(StorePage::Privacy, "nonce");
		for expected in [
			"Google or Apple sign-in when it is offered",
			"OpenCode Zen",
			"opencode.ai",
			"OpenBudget access tokens are stored as one-way hashes",
			"Connected AI apps",
			"verify your identity before taking any action",
			"Sending an email does not delete anything by itself",
			"Plaid",
			"RevenueCat",
			"CoinGecko",
			"DefiLlama",
			"Stripe",
			"Wallet sync is read-only",
			"Privacy mode",
			"Tinfoil",
			"tool requests and results",
			"without saving a chat transcript",
			"period locks and activity records can still contain your account ID",
		] {
			assert!(html.contains(expected), "missing {expected:?}");
		}
		for obsolete in [
			"Not available yet",
			"does not currently offer",
			"PostHog",
			"Shorebird",
			"USDC",
			"Deleting the account within 30 days",
			"we will respond within one month",
			"on this server",
			"switched on",
			"rotated out",
			"we will delete it",
			"will not treat you differently",
			"under data protection law",
			"relevant authorities",
			"we will also tell you in the app",
		] {
			assert!(!html.contains(obsolete), "stale claim {obsolete:?}");
		}
	}

	#[test]
	fn support_and_delete_copy_state_review_verification_and_constraints() {
		let support = render(StorePage::Support, "nonce");
		for expected in [
			"In More or Your budgets, choose Delete my OpenBudget account, then Send deletion request.",
			"verify your identity before taking any action",
			"sending an email does not delete anything by itself",
			"Bank accounts, wallets and paid plans",
			"Privacy mode",
			"Disconnecting a bank stops future imports",
			"Keep secrets out of email",
		] {
			assert!(support.contains(expected), "support missing {expected:?}");
		}
		let delete = render(StorePage::DeleteAccount, "nonce");
		for expected in [
			"Email alone does not delete anything",
			"verify your identity before taking any action",
			"A deletion request does not by itself delete a shared budget, remove other members’ data, or transfer ownership.",
			"We cannot promise a specific deletion date",
			"Backups are another limit",
			"connected AI app access and tokens",
			"Tell us in your deletion request if you want connected AI apps included.",
		] {
			assert!(
				delete.contains(expected),
				"delete page missing {expected:?}"
			);
		}
	}

	#[test]
	fn csp_uses_only_the_response_nonce_for_styles_and_blocks_scripts() {
		let policy = content_security_policy("abc123");
		assert_eq!(
			policy,
			"default-src 'none'; script-src 'none'; style-src 'nonce-abc123'; style-src-attr 'none'; \
			 img-src 'self'; font-src 'self'; connect-src 'none'; base-uri 'none'; form-action 'none'; \
			 frame-ancestors 'none'; object-src 'none'"
		);
	}
}
