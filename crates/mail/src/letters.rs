//! OpenBudget's own emails to the people who use it.
//!
//! Every value placed in a body is escaped, and only fixed wording, or names
//! with their line breaks removed, reach a subject.

use leptoskit_email::prelude::*;
use openbudget_api::WEB_ORIGIN;

use crate::Message;
use crate::address::plain;
use crate::shell::LILAC;
use crate::shell::Letter;
use crate::shell::PINK;
use crate::shell::SKY;
use crate::shell::SUNFLOWER;
use crate::shell::Spot;
use crate::shell::Stamp;
use crate::shell::TANGERINE;
use crate::shell::TEAL;
use crate::shell::address;
use crate::shell::aside;
use crate::shell::code;
use crate::shell::headline;
use crate::shell::say;
use crate::shell::slip;
use crate::shell::sticker;
use crate::shell::swiped;

/// Where a person writes to OpenBudget.
const SUPPORT: &str = "support@kickjump.co";

fn message(letter: Letter<'_>) -> Message {
	let subject = letter.subject.to_owned();
	let RenderedEmail { html, text } = letter.render();
	Message {
		subject,
		text,
		html,
	}
}

/// What a code is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeFor {
	/// Confirming the address of a new account.
	SignUp,
	/// Choosing a new password.
	PasswordReset,
}

/// A code to type into the app, good for `minutes`.
///
/// It has no links at all: a real code email never needs one, so one that
/// has a link is not from us.
#[must_use]
pub fn one_time_code(purpose: CodeFor, digits: &str, minutes: i64) -> Message {
	struct Words {
		subject: &'static str,
		headline: &'static str,
		lead: &'static str,
		name: &'static str,
		spot: Spot,
		unexpected: &'static str,
		why: &'static str,
	}
	let words = match purpose {
		CodeFor::SignUp => Words {
			subject: "Your OpenBudget verification code",
			headline: "Here's your code",
			lead: "Enter it in OpenBudget to confirm your email address and finish creating your account.",
			name: "verification",
			spot: SUNFLOWER,
			unexpected: "If you did not request this, you can ignore this email.",
			why: "You're getting this because someone entered this address to create an OpenBudget account.",
		},
		CodeFor::PasswordReset => Words {
			subject: "Reset your OpenBudget password",
			headline: "Choose a new password",
			lead: "Enter this code in OpenBudget to choose a new one. Your password stays as it is until you do.",
			name: "password reset",
			spot: LILAC,
			unexpected: "If you did not request a password reset, you can ignore this email.",
			why: "You're getting this because someone asked to reset the password of the OpenBudget account with this address.",
		},
	};
	let minutes = minutes.to_string();
	message(Letter {
		subject: words.subject,
		preview: &format!("{digits} is your code. It expires in {minutes} minutes."),
		spot: words.spot,
		stamp: Stamp {
			value: &minutes,
			unit: "min",
		},
		body: vec![
			headline(words.headline),
			say(words.lead),
			slip([code(
				digits,
				format!("Your OpenBudget {} code is {digits}.", words.name),
				words.spot,
			)]),
			say(format!(
				"It expires in {minutes} minutes. {}",
				words.unexpected
			)),
			aside(
				"Keep the code to yourself. OpenBudget never asks for it by phone, email or chat.",
			),
		],
		why: vec![aside(words.why)],
	})
}

/// Tells the owner of an address that already has an account how to get back
/// in. It carries no code: registering never changes an existing account's
/// password.
#[must_use]
pub fn account_exists() -> Message {
	message(Letter {
		subject: "You already have an OpenBudget account",
		preview: "Sign in, or reset your password from the sign-in screen.",
		spot: SKY,
		stamp: Stamp {
			value: "Hi",
			unit: "again",
		},
		body: vec![
			headline("You already have an account"),
			say(
				"Someone asked to create an OpenBudget account with this email address, which already has one.",
			),
			say("To get back in, sign in, or reset your password from the sign-in screen."),
			sticker("Sign in", &format!("{WEB_ORIGIN}/login"), SKY),
			aside(
				"If this wasn't you, you can ignore this email. Nothing about your account has changed.",
			),
		],
		why: vec![aside(
			"You're getting this because someone entered this address to create an OpenBudget account.",
		)],
	})
}

/// How an invitation names a role.
#[must_use]
pub fn role_label(role: &str) -> &'static str {
	match role {
		"owner" => "the owner",
		"admin" => "an admin",
		"accountant" => "the accountant",
		"viewer" => "a viewer",
		_ => "an editor",
	}
}

/// An invitation to join a shared budget, good for `days`.
///
/// `budget` and `inviter` are names people typed: they are reduced to one
/// line, kept out of the HTML markup by escaping, and the subject is the
/// only header they reach.
#[must_use]
pub fn invitation(
	budget: &str,
	role: &str,
	join: &str,
	inviter: Option<&str>,
	days: i64,
) -> Message {
	let budget = plain(budget);
	let who = inviter
		.map(plain)
		.filter(|s| !s.is_empty())
		.unwrap_or_else(|| "Someone".into());
	let lead = format!(
		"{who} invited you to join \"{budget}\" on OpenBudget as {}.",
		role_label(role)
	);
	let lasts = format!("It works once and expires in {}", spelled(days));
	let days = days.to_string();
	message(Letter {
		subject: &format!("{who} invited you to {budget} on OpenBudget"),
		preview: &format!("Accept within {days} days to open the budget together."),
		spot: TEAL,
		stamp: Stamp {
			value: &days,
			unit: "days",
		},
		body: vec![
			headline(format!("Join {budget}")),
			say(lead),
			sticker("Accept the invitation", join, TEAL)
				.plain_text_as(format!("Open this link to accept. {lasts}:\n{join}\n\n")),
			address(join),
			aside(format!("The link is for you alone. {lasts}.")).skip_in_text(),
			aside("If you were not expecting this, you can safely ignore this email."),
		],
		why: vec![aside(format!(
			"You're getting this because {who} entered this address to share a budget."
		))],
	})
}

/// Seven days read better in words; other lifetimes keep their figure.
fn spelled(days: i64) -> String {
	match days {
		1 => "one day".into(),
		7 => "seven days".into(),
		_ => format!("{days} days"),
	}
}

/// What a tracked notice asks for next, every figure and date written out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticeReminder {
	/// What to do, such as `Pay the reduced amount`.
	pub action: &'static str,
	/// Whether doing it means paying. When it does not, the email never leads
	/// with the price: paying can end a challenge.
	pub pays: bool,
	/// Who sent the notice, as the person typed it.
	pub issuer: String,
	/// The last day for it, such as `Mon 14 Dec 2026`.
	pub date: String,
	/// How many days are left. Nothing is sent once it has passed.
	pub days: u8,
	/// What it costs now, such as `£35.00`.
	pub due: Option<String>,
	/// What it costs after that.
	pub rise: Option<Rise>,
	/// What else missing the date, or acting too early, can mean.
	pub warning: Option<&'static str>,
	/// The notice's own reference, as the person typed it.
	pub reference: Option<String>,
}

/// The next, higher price of a notice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rise {
	/// The last day of the price before it.
	pub after: String,
	pub becomes: String,
	pub extra: String,
}

/// A deadline reminder for a tracked notice in budget `budget_id`.
#[must_use]
pub fn notice_reminder(notice: &NoticeReminder, budget_id: &str) -> Message {
	let NoticeReminder { action, date, .. } = notice;
	let issuer = plain(&notice.issuer);
	let days = notice.days.to_string();
	let (when, stamp) = match notice.days {
		0 => (
			"today".to_owned(),
			Stamp {
				value: "Today",
				unit: "last day",
			},
		),
		1 => (
			"tomorrow".to_owned(),
			Stamp {
				value: "1",
				unit: "day left",
			},
		),
		_ => (
			format!("in {days} days"),
			Stamp {
				value: &days,
				unit: "days",
			},
		),
	};

	let label = |text: &str| aside(text).class("mb-[4px]").skip_in_text();
	let figure = |text: &str, sentence: String| {
		say("")
			.class("mb-[6px] text-[30px] leading-[42px] font-extrabold")
			.child(swiped(text, TANGERINE).plain_text_as(sentence))
	};
	let price = notice.due.as_ref().filter(|_| notice.pays);
	let figures = match price {
		Some(due) => vec![
			label("Due now"),
			figure(due, format!("Due now: {due}.")),
			aside(format!("By {date}")).class("mb-0").skip_in_text(),
		],
		None => vec![label("By"), figure(date, format!("Last day: {date}."))],
	};

	let mut body = vec![
		headline(format!("{action} {when}")),
		say("").child(
			Span(format!("From {issuer}."))
				.plain_text_as(format!("{action} {when}, by {date}.\nFrom: {issuer}.")),
		),
		slip(figures),
	];
	if let (Some(due), None) = (&notice.due, price) {
		body.push(say(format!("Due now: {due}.")));
	}
	body.extend(notice.rise.as_ref().map(|rise| {
		say(format!(
			"After {} it becomes {}: missing the date costs {}.",
			rise.after, rise.becomes, rise.extra
		))
	}));
	body.extend(notice.warning.map(say));
	body.extend(
		notice
			.reference
			.as_deref()
			.map(|reference| say(format!("Reference: {}.", plain(reference)))),
	);
	body.push(sticker(
		"Open the notice",
		&format!("{WEB_ORIGIN}/budgets/{budget_id}/more/fines"),
		TANGERINE,
	));
	body.push(aside(
		"OpenBudget shows the step-by-step guide on the notice. It never pays or submits anything for you.",
	));
	body.push(aside(
		"This is guidance, not legal advice. Citizens Advice can help with your case for free.",
	));

	message(Letter {
		subject: &format!("{action} by {date}: {issuer}"),
		preview: &match (price, &notice.rise) {
			(Some(due), Some(rise)) => {
				format!("{due} until {}, then {}.", rise.after, rise.becomes)
			}
			(Some(due), None) => format!("{due} is due {when}, by {date}."),
			(None, _) => format!("{action} {when}, by {date}."),
		},
		spot: TANGERINE,
		stamp,
		body,
		why: vec![aside(
			"You get this email because you asked OpenBudget to remind you about this notice. To stop, open Fines and fees in your budget and turn off Email reminders on the notice.",
		)],
	})
}

/// Tells an address that its account is gone. Fixed wording, nothing from
/// the account.
#[must_use]
pub fn account_deleted() -> Message {
	message(Letter {
		subject: ACCOUNT_DELETED,
		preview: "If you did not delete it, tell us.",
		spot: PINK,
		stamp: Stamp {
			value: "Closed",
			unit: "account",
		},
		body: vec![
			headline("Your account was deleted"),
			say(
				"Your OpenBudget account and every budget you owned were deleted, and every device signed in to it was signed out.",
			),
			say(
				"If you did not delete it, someone else could sign in as you. Check that only you can read this email, and reply to this message to tell us.",
			),
			sticker(
				"I did not delete it",
				&format!(
					"mailto:{SUPPORT}?subject=I%20did%20not%20delete%20my%20OpenBudget%20account"
				),
				PINK,
			)
			.plain_text_as(format!("You can also write to {SUPPORT}.\n\n")),
		],
		why: vec![aside(
			"You're getting this because this address belonged to the account.",
		)],
	})
}

/// The deletion notice's subject.
pub const ACCOUNT_DELETED: &str = "Your OpenBudget account was deleted";

#[cfg(test)]
mod tests {
	use super::*;
	use crate::samples;

	#[test]
	fn invitation_keeps_its_wording_and_escapes_names() {
		let mail = invitation(
			"Home <b>\r\nBcc: x@y.example",
			"viewer",
			"https://openbudget.test/join?invite=obi_abc",
			Some("Ada"),
			7,
		);
		assert_eq!(
			mail.subject,
			"Ada invited you to Home <b> Bcc: x@y.example on OpenBudget"
		);
		assert!(!mail.subject.contains(['\r', '\n']));
		assert!(mail.text.starts_with(
			"Ada invited you to join \"Home <b> Bcc: x@y.example\" on OpenBudget as a viewer.\n"
		));
		assert!(mail.text.contains(
			"It works once and expires in seven days:\nhttps://openbudget.test/join?invite=obi_abc"
		));
		assert!(mail.text.contains("you can safely ignore this email"));
		// Under the button too, to copy to another device or when it is blocked.
		assert!(
			mail.html
				.contains(">https://openbudget.test/join?invite=obi_abc</a>")
		);
		assert_eq!(mail.text.matches("obi_abc").count(), 1);
		assert!(!mail.html.contains("<b>"));
		assert!(mail.html.contains("&lt;b&gt;"));
		assert!(
			mail.html
				.contains("href=\"https://openbudget.test/join?invite=obi_abc\"")
		);
		let nobody = invitation("Home", "editor", "https://x.example/join", None, 7);
		assert!(nobody.subject.starts_with("Someone invited you"));
		assert!(nobody.text.contains("as an editor."));
	}

	#[test]
	fn roles_read_as_people_say_them() {
		for (role, label) in [
			("owner", "the owner"),
			("admin", "an admin"),
			("editor", "an editor"),
			("accountant", "the accountant"),
			("viewer", "a viewer"),
		] {
			assert_eq!(role_label(role), label);
		}
	}

	#[test]
	fn codes_say_how_long_they_last_and_hold_no_link() {
		for (purpose, sentence, unexpected) in [
			(
				CodeFor::SignUp,
				"Your OpenBudget verification code is 402913.",
				"If you did not request this, you can ignore this email.",
			),
			(
				CodeFor::PasswordReset,
				"Your OpenBudget password reset code is 402913.",
				"If you did not request a password reset, you can ignore this email.",
			),
		] {
			let mail = one_time_code(purpose, "402913", 15);
			assert!(mail.text.contains(sentence), "{}", mail.text);
			assert!(mail.text.contains("It expires in 15 minutes."));
			assert!(mail.text.contains(unexpected));
			assert!(!mail.subject.contains("402913"));
			// One unbroken run, so copying it takes the digits alone.
			assert!(mail.html.contains(">402913</span>"));
			assert!(!mail.html.contains("href="));
			// Some clients make a link of any bare address they find.
			assert!(!mail.text.contains("openbudget.fun"));
		}
	}

	#[test]
	fn an_existing_account_gets_a_way_in_and_no_code() {
		let mail = account_exists();
		assert!(mail.text.contains("already has one"));
		assert!(mail.text.contains("Sign in: https://openbudget.fun/login"));
		assert!(!mail.text.bytes().any(|b| b.is_ascii_digit()));
	}

	#[test]
	fn a_notice_reminder_has_both_parts_and_escapes_what_was_typed() {
		let notice = NoticeReminder {
			issuer: "<Council>\n".into(),
			reference: Some("<HK1>".into()),
			..samples::parking_notice()
		};
		let mail = notice_reminder(&notice, "b1");
		assert_eq!(
			mail.subject,
			"Pay the reduced amount by Mon 14 Dec 2026: <Council>"
		);
		for line in [
			"Pay the reduced amount in 3 days, by Mon 14 Dec 2026.",
			"Due now: £35.00.",
			"After Mon 14 Dec 2026 it becomes £70.00: missing the date costs £35.00.",
			"Reference: <HK1>.",
			"Open the notice: https://openbudget.fun/budgets/b1/more/fines",
			"guidance, not legal advice",
			"turn off Email reminders on the notice",
		] {
			assert!(mail.text.contains(line), "{line}\n{}", mail.text);
		}
		assert!(!mail.html.contains("<HK1>") && !mail.html.contains("<Council>"));
		assert!(mail.html.contains("&lt;HK1&gt;"));
	}

	#[test]
	fn the_last_days_of_a_notice_are_named() {
		let on = |days| {
			let notice = NoticeReminder {
				days,
				..samples::driver_notice()
			};
			notice_reminder(&notice, "b1").text
		};
		assert!(on(1).starts_with("Return the Section 172 notice tomorrow, by"));
		assert!(on(0).starts_with("Return the Section 172 notice today, by"));
		assert!(!on(1).contains("Due now"));
	}

	#[test]
	fn a_challenge_leads_with_its_date_and_not_the_price() {
		let mail = notice_reminder(&samples::challenged_notice(), "b1");
		assert!(mail.text.contains("Last day: Mon 28 Dec 2026."));
		assert!(mail.text.contains("Due now: £70.00."));
		assert!(mail.text.contains("Paying ends a challenge"));
		// Only the highlighted figure is a span of its own.
		assert!(mail.html.contains(">Mon 28 Dec 2026</span>"));
		assert!(!mail.html.contains("£70.00</span>"));
	}

	#[test]
	fn a_deleted_account_says_what_went_and_who_to_tell() {
		let mail = account_deleted();
		assert_eq!(mail.subject, ACCOUNT_DELETED);
		for part in [&mail.text, &mail.html] {
			assert!(part.contains("were deleted"));
			assert!(part.contains("reply to this message to tell us"));
			assert!(part.contains(SUPPORT));
		}
	}
}
