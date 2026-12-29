//! The second call that a change which cannot be taken back needs.
//!
//! A tool that deletes changes nothing the first time. It answers what would
//! go and a code, and only a later call carrying that code goes through. The
//! code is signed rather than stored, so it works on every server and leaves
//! nothing to clean up. It holds for one person, one connected app, one tool
//! and one exact state of the records, for [`LIFETIME_MINUTES`]. It cannot be
//! used twice: once the change is made, the state it names is gone.
//!
//! This makes an app stop and show what it is about to do. It does not prove
//! that the person said yes, because the app could send the code back by
//! itself.

use chrono::DateTime;
use chrono::Duration;
use chrono::Utc;
use hmac::Hmac;
use hmac::Mac;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Id;
use serde_json::Value;
use serde_json::json;
use sha2::Sha256;

use crate::api::agent_oauth::constant_time_eq;
use crate::api::agent_oauth::derived_key;
use crate::api::budget::Removal;
use crate::api::state::BackendState;
use crate::api::state::served_app;

/// The argument the second call carries its code in.
const ARGUMENT: &str = "confirmationCode";
/// What the codes' signing key is derived for.
const PURPOSE: &[u8] = b"openbudget-mcp-confirm-v1";
/// How long a person has to answer.
const LIFETIME_MINUTES: i64 = 10;
/// How many hexadecimal characters of the signature a code carries: 128 bits,
/// short enough for a model to copy.
const SIGNATURE_CHARS: usize = 32;

/// Which change a call asks for, and the code it came with, if any.
pub(super) struct Confirmation<'a> {
	key: [u8; 32],
	user: Id<AuthAccount>,
	/// The connected app or access token. An app's id is shared by everyone
	/// who connects it, so a code is bound to the person as well.
	connection: String,
	tool: &'a str,
	/// The state a valid code was given for.
	shown: Option<String>,
	/// Why the code this call came with is worth nothing.
	refused: Option<&'static str>,
}

impl<'a> Confirmation<'a> {
	pub(super) fn read(
		state: &BackendState,
		user: Id<AuthAccount>,
		tool: &'a str,
		args: &Value,
	) -> Self {
		let connection = served_app().map_or_else(String::new, |app| app.connection_id);
		let mut this = Self {
			key: derived_key(&*state.signing_key, PURPOSE),
			user,
			connection,
			tool,
			shown: None,
			refused: None,
		};
		match args.get(ARGUMENT) {
			None | Some(Value::Null) => {}
			Some(code) => {
				match this.checked(code.as_str().unwrap_or_default().trim(), Utc::now()) {
					Ok(shown) => this.shown = Some(shown),
					Err(why) => this.refused = Some(why),
				}
			}
		}
		this
	}

	/// The fingerprint of what the person was shown, when the code is good.
	pub(super) fn expected(&self) -> Option<&str> {
		self.shown.as_deref()
	}

	/// The answer of a call that changed nothing: what would go, and the code
	/// for doing it. `removal` is what the records hold now.
	pub(super) fn ask(&self, removal: &Removal) -> Value {
		let expires = Utc::now() + Duration::minutes(LIFETIME_MINUTES);
		let why = self.refused.or(self.shown.is_some().then_some(
			"What would go has changed since that code was given, or the code is for something else.",
		));
		let next = format!(
			"Nothing has changed yet. Show the person everything in willGo and ask them. Only after they say yes, call {} again with the same arguments and this {ARGUMENT}.",
			self.tool,
		);
		let mut out = json!({
			"confirmationNeeded": true,
			"willGo": removal.going,
			ARGUMENT: self.code(&removal.fingerprint, expires),
			"codeExpiresAt": expires.to_rfc3339(),
			"summaryText": match why {
				Some(why) => format!("{why} {next}"),
				None => next,
			},
		});
		if let Some(why) = why {
			out["codeRefused"] = json!(why);
		}
		out
	}

	/// A code reads `{expiry}-{fingerprint}-{signature}`.
	fn code(&self, fingerprint: &str, expires: DateTime<Utc>) -> String {
		let expires = expires.timestamp();
		format!(
			"{expires}-{fingerprint}-{}",
			self.signature(fingerprint, expires)
		)
	}

	fn checked(&self, code: &str, now: DateTime<Utc>) -> Result<String, &'static str> {
		const UNKNOWN: &str =
			"That confirmation code was not given to this connection for this tool.";
		let mut parts = code.splitn(3, '-');
		let (Some(expires), Some(fingerprint), Some(signature)) =
			(parts.next(), parts.next(), parts.next())
		else {
			return Err(UNKNOWN);
		};
		let Ok(expires) = expires.parse::<i64>() else {
			return Err(UNKNOWN);
		};
		if !constant_time_eq(
			self.signature(fingerprint, expires).as_bytes(),
			signature.as_bytes(),
		) {
			return Err(UNKNOWN);
		}
		if now.timestamp() >= expires {
			return Err("That confirmation code has expired.");
		}
		Ok(fingerprint.to_owned())
	}

	fn signature(&self, fingerprint: &str, expires: i64) -> String {
		let mut mac = Hmac::<Sha256>::new_from_slice(&self.key).expect("HMAC accepts any key");
		// As JSON, so no value can run into the next one.
		mac.update(
			json!([self.user, self.connection, self.tool, fingerprint, expires])
				.to_string()
				.as_bytes(),
		);
		let mut signature = BackendState::hex(&mac.finalize().into_bytes());
		signature.truncate(SIGNATURE_CHARS);
		signature
	}
}

/// `code` as it would read had its time run out, for the end-to-end tests.
#[cfg(test)]
pub(in crate::mcp) fn expired_code(
	state: &BackendState,
	user: Id<AuthAccount>,
	connection: &str,
	tool: &str,
	code: &str,
) -> String {
	let fingerprint = code.split('-').nth(1).expect("a code names a fingerprint");
	Confirmation {
		key: derived_key(&*state.signing_key, PURPOSE),
		user,
		connection: connection.to_owned(),
		tool,
		shown: None,
		refused: None,
	}
	.code(fingerprint, Utc::now() - Duration::seconds(1))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn asking(
		user: Id<AuthAccount>,
		connection: &str,
		tool: &'static str,
	) -> Confirmation<'static> {
		Confirmation {
			key: [7; 32],
			user,
			connection: connection.to_owned(),
			tool,
			shown: None,
			refused: None,
		}
	}

	#[test]
	fn a_code_holds_for_one_person_connection_tool_and_time() {
		let now = Utc::now();
		let (alice, bob) = (Id::new(), Id::new());
		let code = asking(alice, "app", "delete_transaction")
			.code("0123456789abcdef", now + Duration::minutes(1));
		let check = |user, connection, tool, at| asking(user, connection, tool).checked(&code, at);
		assert_eq!(
			check(alice, "app", "delete_transaction", now),
			Ok("0123456789abcdef".to_owned())
		);
		assert!(check(bob, "app", "delete_transaction", now).is_err());
		assert!(check(alice, "other", "delete_transaction", now).is_err());
		assert!(check(alice, "app", "delete_envelope", now).is_err());
		let expired = check(
			alice,
			"app",
			"delete_transaction",
			now + Duration::minutes(1),
		);
		assert_eq!(expired, Err("That confirmation code has expired."));
	}

	#[test]
	fn a_changed_code_is_refused() {
		let now = Utc::now();
		let asked = asking(Id::new(), "app", "delete_transaction");
		let code = asked.code("0123456789abcdef", now + Duration::minutes(1));
		let later = (now + Duration::days(1)).timestamp().to_string();
		let (_, rest) = code.split_once('-').unwrap();
		for bad in [
			String::new(),
			"yes".to_owned(),
			"--".to_owned(),
			format!("{later}-{rest}"),
			code.replace("0123456789abcdef", "1123456789abcdef"),
			code[..code.len() - 1].to_owned(),
			format!("{code}0"),
		] {
			assert!(asked.checked(&bad, now).is_err(), "{bad}");
		}
	}
}
