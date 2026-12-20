//! OpenBudget's own emails to the people who use it, beyond sign-in codes:
//! a notice deadline reminder the owner turned on, and an invitation to a
//! shared budget. Invoice emails to customers are in [`super::template`].
//!
//! Every value placed in a body is text the server stored and validated;
//! the HTML part escapes it, and only fixed wording or stored subjects with
//! line breaks removed reach a header.

use leptoskit_auth::Account as AuthAccount;
use leptoskit_auth::EmailAddress;
use leptoskit_email::prelude::*;
use openbudget_db::Db;
use openbudget_db::Id;

use super::Mail;
use super::template::valid_recipient;

/// The address OpenBudget writes to for an account: its primary confirmed
/// address, else its earliest confirmed one. `None` when it has no confirmed
/// address, so nothing is sent to an address nobody proved they read.
pub(crate) async fn recipient(db: &Db, account: Id<AuthAccount>) -> Option<String> {
	let mut rows = EmailAddress::query()
		.filter(|e| e.account_id.eq(account))
		.all(&db.system("openbudget-reminder-recipient"))
		.await
		.ok()?;
	rows.retain(|e| e.verified_at.is_some());
	rows.sort_by_key(|e| (!e.is_primary, e.created_at));
	let address: &str = rows.first()?.address.as_ref();
	let address = address.to_owned();
	valid_recipient(&address).then_some(address)
}

/// Text that came from a person, made safe for one line: control
/// characters (line breaks included) become spaces.
pub(crate) fn plain(text: &str) -> String {
	text.chars()
		.map(|c| if c.is_control() { ' ' } else { c })
		.collect::<String>()
		.split_whitespace()
		.collect::<Vec<_>>()
		.join(" ")
}

fn page(subject: &str, preview: &str, paragraphs: &[String]) -> String {
	let mut card = Container().class(
		"max-w-[560px] bg-[#ffffff] rounded-[12px] border border-[#e4dfea] px-[32px] py-[24px]",
	);
	for line in paragraphs {
		if line.trim().is_empty() {
			continue;
		}
		card = card.child(
			Text(line.trim()).class("mt-0 mb-[12px] text-[14px] leading-[22px] text-[#16111f]"),
		);
	}
	let document = Html()
		.child(Head().title(subject.to_owned()))
		.child(Preview(preview))
		.child(
			Body()
				.class("bg-[#f6f5f9] font-sans py-[32px] px-[12px]")
				.child(card),
		);
	leptoskit_email::render(&document).html
}

/// A notice deadline reminder: the subject and plain text composed by
/// `planning::notices::compose`, with an HTML part made from the same lines.
pub(crate) fn notice_reminder(to: String, subject: &str, text: &str) -> Mail {
	let subject = plain(subject);
	let lines: Vec<String> = text.lines().map(str::to_owned).collect();
	let preview = lines.first().cloned().unwrap_or_default();
	Mail {
		html: page(&subject, &preview, &lines),
		to,
		reply_to: None,
		subject,
		text: text.to_owned(),
	}
}

/// How the earlier server named a role in an invitation.
pub(crate) fn role_label(role: &str) -> &'static str {
	match role {
		"owner" => "the owner",
		"admin" => "an admin",
		"accountant" => "the accountant",
		"viewer" => "a viewer",
		_ => "an editor",
	}
}

/// The link that accepts an invitation, as the app reads it
/// (`components/people.rs`).
pub(crate) fn join_url(public_origin: &str, token: &str) -> String {
	let token: String = token
		.bytes()
		.map(|b| {
			match b {
				b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
					(b as char).to_string()
				}
				_ => format!("%{b:02X}"),
			}
		})
		.collect();
	format!(
		"{}/join?invite={token}",
		public_origin.trim_end_matches('/')
	)
}

/// An invitation to join a shared budget, worded as the earlier server's.
///
/// `budget` and `inviter` are names people typed: they are reduced to one
/// line, kept out of the HTML markup by escaping, and the subject is the
/// only header they reach.
pub(crate) fn invite(
	to: String,
	budget: &str,
	role: &str,
	join: &str,
	inviter: Option<&str>,
) -> Mail {
	let budget = plain(budget);
	let who = inviter
		.map(plain)
		.filter(|s| !s.is_empty())
		.unwrap_or_else(|| "Someone".into());
	let role = role_label(role);
	let subject = format!("{who} invited you to {budget} on OpenBudget");
	let lines = [
		format!("{who} invited you to join \"{budget}\" on OpenBudget as {role}."),
		String::new(),
		"Open this link to accept. It works once and expires in seven days:".to_owned(),
		join.to_owned(),
		String::new(),
		"If you were not expecting this, you can safely ignore this email.".to_owned(),
	];
	Mail {
		html: page(&subject, &lines[0], &lines),
		to,
		reply_to: None,
		subject,
		text: format!("{}\n", lines.join("\n")),
	}
}

// PARITY-SEAM: `api/budget.rs` ("member", "createInvite") belongs to the
// household workstream. After the invite row is inserted, when the request
// named an email, it should call:
//
//     let sent = crate::mail::reminders::send_invite(state, email, &entity.name, &role, &raw_token, inviter).await;
//
// and answer `"emailSent": sent`, as the earlier server did. A failed or
// unconfigured send leaves the invite in place (the inviter can still share
// the link).
/// Sends an invitation. `false` when mail is not configured, the address is
/// not one, or the provider refused: the invite stands either way.
#[cfg_attr(
	not(test),
	allow(
		dead_code,
		reason = "called once the household seam above is connected"
	)
)]
pub(crate) async fn send_invite(
	state: &crate::BackendState,
	email: &str,
	budget: &str,
	role: &str,
	token: &str,
	inviter: Option<&str>,
) -> bool {
	let Some(mailer) = state.auth_mailer.as_ref() else {
		return false;
	};
	let to = email.trim().to_ascii_lowercase();
	if !valid_recipient(&to) {
		return false;
	}
	let mail = invite(
		to,
		budget,
		role,
		&join_url(&state.public_origin, token),
		inviter,
	);
	match mailer.send(mail).await {
		Ok(()) => true,
		Err(_) => {
			eprintln!("mail: an invitation could not be sent");
			false
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn invitation_keeps_the_earlier_wording_and_escapes_names() {
		let mail = invite(
			"new@example.com".into(),
			"Home <b>\r\nBcc: x@y.example",
			"viewer",
			"https://openbudget.test/join?invite=obi_abc",
			Some("Ada"),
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
		assert!(!mail.html.contains("<b>"));
		assert!(mail.html.contains("&lt;b&gt;"));
		let nobody = invite(
			"n@example.com".into(),
			"Home",
			"editor",
			"https://x.example/join",
			None,
		);
		assert!(nobody.subject.starts_with("Someone invited you"));
		assert!(nobody.text.contains("as an editor."));
	}

	#[test]
	fn join_links_match_the_app_and_encode_the_token() {
		assert_eq!(
			join_url("https://openbudget.test/", "obi_abc"),
			"https://openbudget.test/join?invite=obi_abc"
		);
		assert_eq!(
			join_url("https://x.example", "a&b=c"),
			"https://x.example/join?invite=a%26b%3Dc"
		);
	}

	#[test]
	fn roles_read_as_the_earlier_server_wrote_them() {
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
	fn notice_reminder_has_both_parts_and_escapes_the_issuer() {
		let mail = notice_reminder(
			"me@example.com".into(),
			"Pay by Mon 14 Dec 2026: <Council>\n",
			"Pay in 3 days, by Mon 14 Dec 2026.\nReference: <HK1>.",
		);
		assert_eq!(mail.subject, "Pay by Mon 14 Dec 2026: <Council>");
		assert!(mail.text.contains("Reference: <HK1>."));
		assert!(!mail.html.contains("<HK1>"));
		assert!(mail.html.contains("&lt;HK1&gt;"));
		assert_eq!(mail.reply_to, None);
	}
}
