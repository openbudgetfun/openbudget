//! Read-only store reconciliation. Only native code can verify and clear a claim.

use serde::Deserialize;
use serde::Serialize;

use super::Error;
use super::decode;
use super::encode;
use super::host;
use super::method;

/// An opaque native claim identifier. Keep it with the operation being checked.
#[derive(Clone, PartialEq, Eq)]
pub struct Attempt(String);

impl std::fmt::Debug for Attempt {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str("Attempt(..)")
	}
}

impl Attempt {
	fn parse(value: String) -> Result<Self, Error> {
		// Native claims are canonical, lowercase random UUIDs on both platforms.
		if value.len() != 36 {
			return Err(Error::Store);
		}
		for (i, b) in value.bytes().enumerate() {
			let valid = match i {
				8 | 13 | 18 | 23 => b == b'-',
				14 => b == b'4',
				19 => matches!(b, b'8' | b'9' | b'a' | b'b'),
				_ => b.is_ascii_digit() || matches!(b, b'a'..=b'f'),
			};
			if !valid {
				return Err(Error::Store);
			}
		}
		Ok(Self(value))
	}
}

/// Evidence for one configured account. Only `Settled` proves a successful check.
#[derive(Debug, PartialEq, Eq)]
pub enum Reconciliation {
	/// No local claim. No conclusions about prior purchases can be drawn.
	NoClaim,
	/// A peek, or a fresh read without matching evidence.
	Unresolved {
		attempt: Attempt,
		/// The last purchase dispatched by this plugin instance owns the claim.
		/// A cold start has no such association with a live operation.
		from_caller: bool,
	},
	/// A fresh matching subscription was verified and this exact claim removed.
	Settled(Attempt),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Request<'a> {
	app_user_id: &'a str,
	#[serde(skip_serializing_if = "Option::is_none")]
	expected_attempt: Option<&'a str>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
enum Reply {
	NoClaim {},
	Unresolved {
		attempt: String,
		#[serde(rename = "fromCaller")]
		from_caller: bool,
	},
	Settled {
		attempt: String,
	},
}

fn checked(reply: &[u8], expected: Option<&Attempt>) -> Result<Reconciliation, Error> {
	match decode::<Reply>(reply)? {
		Reply::NoClaim {} => Ok(Reconciliation::NoClaim),
		Reply::Unresolved {
			attempt,
			from_caller,
		} => {
			let attempt = Attempt::parse(attempt)?;
			if expected.is_some_and(|id| id != &attempt) {
				return Err(Error::Store);
			}
			Ok(Reconciliation::Unresolved {
				attempt,
				from_caller,
			})
		}
		Reply::Settled { attempt } => {
			let attempt = Attempt::parse(attempt)?;
			if expected != Some(&attempt) {
				return Err(Error::Store);
			}
			Ok(Reconciliation::Settled(attempt))
		}
	}
}

/// Peek with `None` without contacting the store. Pass the same returned attempt
/// to request one fresh check. Neither mode purchases or restores anything.
/// Never substitute a later peek for an operation's saved attempt.
///
/// # Errors
///
/// An unsupported host, stale owner or attempt, failed read or failed cleanup
/// produces an error. All errors leave the caller without proof of settlement.
pub async fn reconcile(
	app_user_id: &str,
	expected: Option<&Attempt>,
) -> Result<Reconciliation, Error> {
	if app_user_id.trim().is_empty() {
		return Err(Error::Invalid);
	}
	let request = encode(&Request {
		app_user_id,
		expected_attempt: expected.map(|id| id.0.as_str()),
	})?;
	checked(&host::call(method::RECONCILE, &request).await?, expected)
}

#[cfg(test)]
mod tests {
	use super::*;

	const ID: &str = "42f51a03-44f3-40b5-98ab-23db9aab82ef";
	const PEEK: &[u8] =
		br#"{"unresolved":{"attempt":"42f51a03-44f3-40b5-98ab-23db9aab82ef","fromCaller":false}}"#;
	const SETTLED: &[u8] = br#"{"settled":{"attempt":"42f51a03-44f3-40b5-98ab-23db9aab82ef"}}"#;

	#[test]
	fn peek_then_verify_requires_the_same_attempt() {
		assert_eq!(method::RECONCILE, 6);
		let mut request = Request {
			app_user_id: "fixture",
			expected_attempt: None,
		};
		assert_eq!(encode(&request).unwrap(), br#"{"appUserId":"fixture"}"#);
		let Reconciliation::Unresolved {
			attempt,
			from_caller: false,
		} = checked(PEEK, None).unwrap()
		else {
			panic!("missing cold-start claim")
		};
		request.expected_attempt = Some(&attempt.0);
		assert_eq!(
			encode(&request).unwrap(),
			br#"{"appUserId":"fixture","expectedAttempt":"42f51a03-44f3-40b5-98ab-23db9aab82ef"}"#
		);
		assert_eq!(
			checked(SETTLED, Some(&attempt)),
			Ok(Reconciliation::Settled(attempt.clone()))
		);
		assert_eq!(checked(PEEK, Some(&attempt)), checked(PEEK, None));
		assert_eq!(
			checked(br#"{"noClaim":{}}"#, Some(&attempt)),
			Ok(Reconciliation::NoClaim)
		);
		assert_eq!(checked(SETTLED, None), Err(Error::Store));
		let other = Attempt::parse(ID.replace("42f5", "43f5")).unwrap();
		for reply in [PEEK, SETTLED] {
			assert_eq!(checked(reply, Some(&other)), Err(Error::Store));
		}
	}

	#[tokio::test]
	async fn old_or_malformed_hosts_cannot_confirm() {
		assert_eq!(method::CUSTOMER, 5);
		let legacy = br#"{"activeProducts":["fixture"],"managementUrl":null}"#;
		assert!(decode::<crate::Customer>(legacy).is_ok());
		for reply in [
			legacy.as_slice(),
			br#"{"unresolved":{"attempt":"bad","fromCaller":true}}"#,
			br#"{"noClaim":{"unexpected":true}}"#,
			br#"{"settled":{}}"#,
			br#"{}"#,
		] {
			assert_eq!(checked(reply, None), Err(Error::Store));
		}
		assert_eq!(reconcile(" ", None).await, Err(Error::Invalid));
		assert_eq!(reconcile("fixture", None).await, Err(Error::Unavailable));
	}
}
