//! Every email with invented data, for the gallery and the tests.

use crate::Message;
use crate::invoice;
use crate::invoice::Brand;
use crate::invoice::InvoiceEmail;
use crate::invoice::Kind;
use crate::invoice::Summary;
use crate::letters;
use crate::letters::CodeFor;
use crate::letters::NoticeReminder;
use crate::letters::Rise;

/// An invoice with everything filled in.
#[must_use]
pub fn invoice() -> InvoiceEmail {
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

/// A parking charge three days before its lower price ends.
#[must_use]
pub fn parking_notice() -> NoticeReminder {
	NoticeReminder {
		action: "Pay the reduced amount",
		pays: true,
		issuer: "Exampleton Council".into(),
		date: "Mon 14 Dec 2026".into(),
		days: 3,
		due: Some("£35.00".into()),
		rise: Some(Rise {
			after: "Mon 14 Dec 2026".into(),
			becomes: "£70.00".into(),
			extra: "£35.00".into(),
		}),
		warning: None,
		reference: Some("EX1234567".into()),
	}
}

/// A speeding notice that asks who was driving, on its last day.
#[must_use]
pub fn driver_notice() -> NoticeReminder {
	NoticeReminder {
		action: "Return the Section 172 notice",
		pays: false,
		issuer: "Exampleshire Police".into(),
		date: "Mon 28 Dec 2026".into(),
		days: 0,
		due: None,
		rise: None,
		warning: Some(
			"Not returning the Section 172 notice can mean 6 penalty points (MS90) and a court case.",
		),
		reference: None,
	}
}

/// A parking charge a week before the last day to challenge it.
#[must_use]
pub fn challenged_notice() -> NoticeReminder {
	NoticeReminder {
		action: "Challenge or appeal",
		pays: false,
		date: "Mon 28 Dec 2026".into(),
		days: 7,
		due: Some("£70.00".into()),
		rise: None,
		warning: Some("Paying ends a challenge, so a challenge goes in before any payment."),
		..parking_notice()
	}
}

/// One email of every kind, each with a short name.
#[must_use]
pub fn all() -> Vec<(&'static str, Message)> {
	let invoice = || {
		let mut email = invoice();
		email.invoice.customer_name = "Customer Co".into();
		email
	};
	let unbranded = InvoiceEmail {
		brand: Brand {
			name: "Marigold Bakery".into(),
			accent: "#FDE047".into(),
			logo_url: None,
		},
		subject: "Invoice MB-204 from Marigold Bakery".into(),
		message: None,
		reply_to: None,
		footer: None,
		..invoice()
	};
	let reminder = |late: bool, subject: &str| InvoiceEmail {
		kind: Kind::Reminder,
		subject: subject.into(),
		preview: format!(
			"£1,440.00 {}due on 31 Dec 2026.",
			if late { "was " } else { "" }
		),
		invoice: Summary {
			late,
			..invoice().invoice
		},
		message: None,
		..invoice()
	};
	vec![
		(
			"sign-up-code",
			letters::one_time_code(CodeFor::SignUp, "402913", 15),
		),
		(
			"password-reset-code",
			letters::one_time_code(CodeFor::PasswordReset, "718264", 15),
		),
		("account-exists", letters::account_exists()),
		(
			"invitation",
			letters::invitation(
				"The Nest",
				"editor",
				"https://openbudget.fun/join?invite=obi_exampleexampleexampleexampleexampleexamplee",
				Some("Robin"),
				7,
			),
		),
		(
			"notice-parking",
			letters::notice_reminder(&parking_notice(), "example"),
		),
		(
			"notice-challenge",
			letters::notice_reminder(&challenged_notice(), "example"),
		),
		(
			"notice-driver",
			letters::notice_reminder(&driver_notice(), "example"),
		),
		("account-deleted", letters::account_deleted()),
		("invoice", invoice::render(&invoice())),
		("invoice-no-logo", invoice::render(&unbranded)),
		(
			"invoice-due-soon",
			invoice::render(&reminder(
				false,
				"Reminder: invoice INV-0001 is due on 31 Dec 2026",
			)),
		),
		(
			"invoice-overdue",
			invoice::render(&reminder(
				true,
				"Overdue: invoice INV-0001 from Acme Studio",
			)),
		),
	]
}
