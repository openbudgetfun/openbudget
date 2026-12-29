use crate::{Page, SOURCE};
use leptoskit_web::html::*;

#[path = "../../../src/feature_disclosures.rs"]
mod disclosures;

const SUPPORT: &str = "support@kickjump.co";
const UPDATED: &str = "21 December 2026";

fn email() -> HtmlElement {
	a().attr("href", format!("mailto:{SUPPORT}")).text(SUPPORT)
}

fn deletion_email() -> HtmlElement {
	a().text(SUPPORT).attr(
		"href",
		format!("mailto:{SUPPORT}?subject=Delete%20my%20OpenBudget%20account"),
	)
}

struct Section {
	id: &'static str,
	title: &'static str,
	blocks: Vec<HtmlElement>,
}

fn bullets<const N: usize>(items: [&str; N]) -> HtmlElement {
	ul().children(items.map(|text| li().text(text)))
}

fn legal(title: &str, intro: Vec<HtmlElement>, sections: Vec<Section>) -> HtmlElement {
	let contents =
		nav()
			.class("legal-contents")
			.attr("aria-label", "On this page")
			.child(ol().children(sections.iter().map(|item| {
				li().child(a().attr("href", format!("#{}", item.id)).text(item.title))
			})));
	main().id("main").class("legal").child(
		article()
			.class("legal-sheet")
			.child(h1().class("legal-title").text(title))
			.child(
				p().class("legal-updated")
					.text(format!("Last updated {UPDATED}")),
			)
			.children(intro)
			.child_opt((sections.len() > 2).then_some(contents))
			.children(sections.into_iter().map(|item| {
				section()
					.id(item.id)
					.class("legal-section")
					.child(h2().text(item.title))
					.children(item.blocks)
			})),
	)
}

pub fn privacy() -> Page {
	let title = "Privacy policy";
	let intro = vec![
		p().text("OpenBudget is an envelope budgeting app for iPhone, iPad, Android, the web and desktop. This policy explains what we collect when you use it, why, who it goes to, and the choices you have. KickJump Limited operates OpenBudgetFun, which we call OpenBudget here."),
		p().text("The short version: we store what you put into OpenBudget so it works on every device, we never sell it, we show no ads, and we do not track you across other apps or websites."),
		p().text("OpenBudget's code is ").child(a().attr("href", SOURCE).attr("rel", "noopener").child("open source")).child(", so you can check every statement on this page against what the app and server actually do."),
	];
	let sections = vec![
		Section {
			id: "what-we-collect",
			title: "What we collect",
			blocks: vec![
				p().text("Your account"),
				bullets([
					"Your email address, and a scrambled (hashed) version of your password if you sign in with email. We never store the password itself.",
					"If you sign in with Apple or Google, the account identifier they give us, your email address, and your name if you choose to share it.",
					"Your settings, such as your display currency.",
				]),
				p().text("What you put into your budget"),
				bullets([
					"Your books: their names, country, currency, time zone and tax year.",
					"Accounts, balances, transactions, payees, envelopes, goals, notes, recurring transactions, rules, journals and anything you import from a CSV file.",
					"A history of changes to your books, so you can see who changed what and undo mistakes.",
					"Your tax profile answers, such as where you are tax resident, your filing status and the allowances that apply to you. We never ask for a tax identification or social security number.",
				]),
				p().text("Linked bank accounts"),
				bullets([
					disclosures::BANKS,
					disclosures::MONZO,
					disclosures::TOKENS,
					disclosures::DISCONNECT,
				]),
				p().text("Crypto wallets"),
				p().text(disclosures::WALLETS),
				p().text("Money guide and Privacy mode"),
				bullets([
					disclosures::GUIDE,
					disclosures::PRIVATE,
					disclosures::VISIBLE,
					"When you use the AI document reader, OpenCode Zen receives the content you submit and context such as account and category names, currency, locale and date.",
					"If you create access tokens for AI apps, we store a one-way hash of each token.",
				]),
				p().text("Paid plans"),
				p().text(disclosures::PLANS),
				p().text("Usage and technical data"),
				bullets([
					"Server logs that record which features were called, when, how long they took and any errors, linked to your account so we can fix problems.",
				]),
			],
		},
		Section {
			id: "how-we-use-it",
			title: "How we use it",
			blocks: vec![
				bullets([
					"To run OpenBudget: store and sync your budget, calculate balances, net worth and tax figures, read your linked banks and wallets, and answer your questions in the Money guide.",
					"To sign you in, keep your account secure, and send the emails the service needs, such as verification codes.",
					"To process your subscription.",
					"To find and fix bugs and understand which features are used, so we can improve them.",
					"To meet legal obligations, such as keeping payment records.",
				]),
				p().text("We do not sell your data, use it for advertising, or use your budget to train AI models. Where the law asks for a legal basis, we rely on providing the service you asked for, our legitimate interest in keeping it secure and working, and legal obligations."),
			],
		},
		Section {
			id: "who-we-share-it-with",
			title: "Who we share it with",
			blocks: vec![
				p().text("We share data only with services that help us run OpenBudget, only what each one needs, and only to do that job:"),
				ul()
					.child(li().text("Cloud hosting providers, which run our servers and database."))
					.child(li().text("An email delivery provider, which sends sign-in codes and service emails."))
					.child(li().child(a().attr("href", "https://plaid.com/legal/#end-user-privacy-policy").attr("rel", "noopener").child("Plaid")).child(", when you link a bank."))
					.child(li().text(disclosures::WALLET_PROVIDERS))
					.child(li().text(disclosures::PRICES))
					.child(li().text(disclosures::BILLING))
					.child(li().text("OpenCode Zen, your chosen AI provider or Tinfoil, depending on the feature you use and your Money guide settings."))
					.child(li().text("AI apps you connect can read budget data and make changes within the permissions you grant until you disconnect them.")),
				p().text("We may also disclose data if the law requires it, to protect people's safety, or as part of a merger or sale of OpenBudget, in which case this policy continues to apply."),
			],
		},
		Section {
			id: "keeping-it-and-deleting-it",
			title: "Keeping it and deleting it",
			blocks: vec![
				p().text("We keep your data while you have an account, so your budget is there when you come back."),
				p().text("Choose Delete my OpenBudget account in More or Your budgets, then Send deletion request, or email ").child(email()).child(" from your account address. We review requests and verify your identity before taking action. See ").child(a().attr("href", "/delete-account").child("Deleting your account")).child(" for details."),
				p().text(disclosures::SHARED_HISTORY),
				p().text("Some records may need to be kept. Payment providers may retain purchase records, and service providers may keep request logs under their own policies. Contact us about backups and timing."),
			],
		},
		Section {
			id: "your-choices-and-rights",
			title: "Your choices and rights",
			blocks: vec![
				bullets([
					"See and export your data: Settings, Export Budget copies all of your budget data, and the Taxes screen exports your tax summary.",
					"Correct it: edit or delete anything you have entered at any time.",
					"You can disconnect a bank, remove a wallet or revoke access for a connected AI app.",
					"Request account deletion as described above.",
				]),
				p().text("Depending on where you live, including the UK, the European Economic Area and California, you may also have the right to request a copy of your data, object to or restrict how we use it, and complain to your data protection authority. Email ").child(email()).child(" and we will respond within one month. We will not treat you differently for using these rights. We do not sell or share personal information for cross-context behavioural advertising."),
			],
		},
		Section {
			id: "security",
			title: "Security",
			blocks: vec![
				p().text("Data travels to and from OpenBudget over encrypted connections. Bank tokens, AI provider keys and extended Bitcoin public key descriptors are encrypted in our database, and agent access tokens are stored only as one-way hashes. No system is perfectly secure, so if we learn of a breach that affects you, we will tell you and the authorities as the law requires."),
			],
		},
		Section {
			id: "where-your-data-is-processed",
			title: "Where your data is processed",
			blocks: vec![
				p().text("OpenBudget and the services above may process your data in the United States and other countries. When data leaves the UK or the European Economic Area, we rely on the safeguards the law provides, such as standard contractual clauses."),
			],
		},
		Section {
			id: "children",
			title: "Children",
			blocks: vec![
				p().text("OpenBudget is not meant for children under 16, and we do not knowingly collect data from them. If you believe a child has given us data, contact us and we will delete it."),
			],
		},
		Section {
			id: "changes-and-contact",
			title: "Changes and contact",
			blocks: vec![
				p().text("If we change this policy, we will update the date at the top. For a significant change, we will also tell you in the app or by email before it takes effect. Questions or requests: ").child(email()).child("."),
			],
		},
	];
	Page {
		path: "/privacy",
		title: format!("{title} | OpenBudget"),
		description: "What OpenBudget collects, why, who it goes to, and how to see, export or delete it.",
		content: legal(title, intro, sections),
	}
}

pub fn terms() -> Page {
	let title = "Terms of service";
	let intro = vec![
		p().text("These terms are the agreement between you and the team that runs OpenBudget (\"we\") when you use the OpenBudget apps, the web app, the API and paid plans (together, \"the service\"). By creating an account or using the service, you agree to them."),
	];
	let sections = vec![
		Section {
			id: "your-account",
			title: "Your account",
			blocks: vec![
				bullets([
					"You must be at least 16, or the age of digital consent where you live if that is higher, to use OpenBudget.",
					"Give accurate sign-in details and keep them, and any access tokens you create, private. You are responsible for what happens under your account and its tokens.",
					"You can stop using OpenBudget and request account deletion at any time.",
				]),
			],
		},
		Section {
			id: "your-data",
			title: "Your data",
			blocks: vec![
				p().text("What you put into OpenBudget stays yours. You give us permission to store, process and display it only to run the service for you, as described in our ").child(a().attr("href", "/privacy").child("privacy policy")).child(". You can export it at any time."),
			],
		},
		Section {
			id: "guidance-not-advice",
			title: "Guidance, not advice",
			blocks: vec![
				p().text("OpenBudget helps you organise your money and prepare for tax. Tax reports, tax-saving ideas, the Money guide and anything an agent suggests are general guidance based on the figures you entered and the rules we have researched. They are not regulated financial, investment, legal or tax advice, and they may be incomplete, out of date or wrong for your situation. Check important decisions, and anything you file with a tax authority, with a qualified adviser."),
				p().text("Exchange rates, crypto prices and bank or blockchain data come from third parties and may be delayed or inaccurate. OpenBudget shows where each figure comes from and how old it is so you can judge it."),
			],
		},
		Section {
			id: "openbudget-plus",
			title: "OpenBudget Plus and Private",
			blocks: vec![
				bullets([
					"OpenBudget Plus costs US$20 a month and Private costs US$30 a month. Each includes US$5 of Money guide usage per billing period. Your store may show a local price. Unused usage does not carry over. We will tell you before the price or the included usage changes.",
					"If you subscribe through the App Store or Google Play, that store bills you, your subscription renews automatically until you cancel it in your store account, and refunds follow the store's rules.",
					"If you subscribe by card, Stripe bills you each month until you cancel through the billing portal on the web.",
					"When you cancel, your plan stays active until the end of the period you have paid for. Except where the law or a store requires otherwise, payments are not refunded.",
				]),
			],
		},
		Section {
			id: "using-openbudget-fairly",
			title: "Using OpenBudget fairly",
			blocks: vec![
				p().text("Do not:"),
				bullets([
					"Use OpenBudget for anything illegal, or to handle other people's money or data without their permission.",
					"Try to break, overload, probe or get around the security or usage limits of the service.",
					"Use the Money guide, the API or access tokens to resell the service or run it as a service for others.",
					"Add wallets, bank accounts or data you have no right to use.",
				]),
				p().text("We may suspend or close an account that breaks these terms, after warning you where we reasonably can."),
			],
		},
		Section {
			id: "open-source",
			title: "Open source",
			blocks: vec![
				p().text("OpenBudget's code is published under the ").child(a().attr("href", "https://github.com/openbudgetfun/openbudget/blob/main/LICENSE").attr("rel", "noopener").child("Apache License 2.0")).child(". That licence covers the code. These terms cover the service we run. The OpenBudget name and logo are not licensed for other products."),
			],
		},
		Section {
			id: "third-party-services",
			title: "Third-party services",
			blocks: vec![
				p().text("Bank connections, payments, app stores, blockchains and AI providers, including any provider or agent you connect yourself, are run by others under their own terms. We are not responsible for how they work."),
			],
		},
		Section {
			id: "changes-and-availability",
			title: "Changes and availability",
			blocks: vec![
				p().text("We keep improving OpenBudget, so features change. We work to keep the service running, but it may sometimes be unavailable, and we may stop offering it. If we do, we will give you at least 30 days' notice to export your data. We will tell you in the app or by email before changes to these terms take effect. If you keep using OpenBudget afterwards, the new terms apply."),
			],
		},
		Section {
			id: "liability",
			title: "Liability",
			blocks: vec![
				p().text("The service is provided \"as is\". As far as the law allows, we are not liable for indirect or consequential losses, for decisions you make based on OpenBudget, or for penalties or interest from tax filings, and our total liability to you is limited to what you paid us in the 12 months before the claim. Nothing in these terms limits rights you have as a consumer that the law does not let us exclude."),
			],
		},
		Section {
			id: "contact",
			title: "Contact",
			blocks: vec![
				p().text("Questions about these terms: ").child(email()).child("."),
			],
		},
	];
	Page {
		path: "/terms",
		title: format!("{title} | OpenBudget"),
		description: "The agreement between you and OpenBudget when you use the apps, the web app and paid plans.",
		content: legal(title, intro, sections),
	}
}

pub fn support() -> Page {
	let title = "Support";
	let intro = vec![
		p().text("Stuck, or found something that looks wrong? Email ")
			.child(email())
			.child(" and we will get back to you."),
	];
	let sections = vec![
		Section {
			id: "report-a-bug-or-suggest-an-idea",
			title: "Report a bug or suggest an idea",
			blocks: vec![
				p().text("OpenBudget is open source. You can report bugs and suggest features on ").child(a().attr("href", format!("{SOURCE}/issues")).attr("rel", "noopener").child("GitHub")).child(". Please leave amounts, account names and other personal details out of public issues, and email us instead if a bug needs them."),
			],
		},
		Section {
			id: "your-subscription",
			title: "Your subscription",
			blocks: vec![
				p().text(disclosures::AVAILABILITY),
				p().text(disclosures::PRIVATE_HELP),
				bullets([
					"App Store: open Settings on your iPhone or iPad, tap your name, then Subscriptions.",
					"Google Play: open the Play Store, tap your profile, then Payments and subscriptions.",
					"For card payments, open your plan on the web and choose Manage.",
				]),
			],
		},
		Section {
			id: "your-data",
			title: "Your data",
			blocks: vec![
				ul()
					.child(li().text("Export your budget from Settings, Export Budget, or your tax summary from the Taxes screen."))
					.child(li().child(a().attr("href", "/delete-account").child("Delete your account")).child(" in the app or by email."))
					.child(li().text("Read how we handle your data in our ").child(a().attr("href", "/privacy").child("privacy policy")).child(", and the rules of the service in our ").child(a().attr("href", "/terms").child("terms")).child(".")),
			],
		},
		Section {
			id: "before-you-ask",
			title: "Before you ask",
			blocks: vec![
				p().text("Tax reports and the Money guide are guidance, not regulated financial or tax advice, so we cannot advise on your personal tax position. The ").child(a().attr("href", "/#questions").child("questions on our home page")).child(" cover how envelope budgeting, currencies and pricing work."),
			],
		},
	];
	Page {
		path: "/support",
		title: format!("{title} | OpenBudget"),
		description: "Get help with OpenBudget: contact us, report a bug, manage your subscription or delete your account.",
		content: legal(title, intro, sections),
	}
}

pub fn delete_account() -> Page {
	let title = "Deleting your account";
	let intro = vec![
		p().text("You can request deletion of your OpenBudget account and its data. Export anything you want to keep first. Deletion cannot be undone."),
	];
	let sections = vec![
		Section {
			id: "in-the-app",
			title: "In the app",
			blocks: vec![
				ul()
					.child(li().text("Open OpenBudget on your phone, computer or at ").child(a().attr("href", crate::APP).attr("rel", "noopener").child("openbudget.fun")).child(" and sign in."))
					.child(li().text("In More or Your budgets, choose Delete my OpenBudget account, then Send deletion request.")),
				p().text("We review requests and verify your identity before taking action. Tell us about any shared budgets. A request does not cancel a subscription. Cancel separately in the App Store, Google Play or the card billing portal."),
			],
		},
		Section {
			id: "by-email",
			title: "By email",
			blocks: vec![
				p().text("If you cannot sign in, email ").child(deletion_email()).child(" from the address on your account. We will review your request and verify your identity before taking action."),
			],
		},
		Section {
			id: "what-is-deleted",
			title: "What a request can cover",
			blocks: vec![
				bullets([
					"Your sign-in details and settings.",
					"The books you own, with their accounts, transactions, envelopes, goals, recurring transactions, rules, journals and change history.",
					"Linked bank connections and crypto wallets, including encrypted bank tokens and wallet descriptors.",
					"Tax profiles and categories.",
					"Money guide conversations and suggestions, your AI provider settings, and every agent access token.",
				]),
			],
		},
		Section {
			id: "what-is-kept",
			title: "What may be kept",
			blocks: vec![
				bullets([
					"Payment and subscription records that the law requires us to keep.",
					"Purchase records that Apple, Google, RevenueCat and Stripe hold under their own policies.",
					"Request logs that banking, blockchain and AI services keep under their own retention rules.",
					disclosures::SHARED_HISTORY,
					"Copies in backups. Contact us to discuss timing and limitations.",
				]),
				p().text("Our ").child(a().attr("href", "/privacy").child("privacy policy")).child(" has the details, and ").child(deletion_email()).child(" can answer any question."),
			],
		},
	];
	Page {
		path: "/delete-account",
		title: format!("{title} | OpenBudget"),
		description: "How to request account deletion in the app or by email and what may be kept afterwards.",
		content: legal(title, intro, sections),
	}
}
