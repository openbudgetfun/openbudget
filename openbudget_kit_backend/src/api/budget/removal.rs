//! A delete an outside app has to ask for twice.
//!
//! The first time, the delete runs in full inside its own transaction and is
//! rolled back, so it answers exactly what would go, or the refusal the real
//! delete would give. The second time names the fingerprint of what was
//! shown, and is kept only when the rows still have it. The rows are read
//! under the same locks the delete holds, so nothing can change in between.

use serde_json::Value;

use crate::api::state::BackendState;

/// How many hexadecimal characters of the hash name what would go. The code
/// built on it is signed, so this only has to tell one state of a person's
/// own records from another.
const FINGERPRINT_CHARS: usize = 16;

/// What a delete took, or would take.
pub(crate) struct Removal {
	/// The rows, written for a person to check.
	pub(crate) going: Value,
	/// Names every row that would go, and every value in it.
	pub(crate) fingerprint: String,
	/// Whether it is gone. When it is not, nothing changed.
	pub(crate) done: bool,
}

impl Removal {
	/// `going` is what the person is shown and `rows` whatever else the
	/// delete touches. It is done only when `expected` names this very state.
	pub(crate) fn new(going: Value, rows: &Value, expected: Option<&str>) -> Self {
		let mut fingerprint = BackendState::sha256_hex(format!("{going}\0{rows}").as_bytes());
		fingerprint.truncate(FINGERPRINT_CHARS);
		Self {
			done: expected == Some(fingerprint.as_str()),
			going,
			fingerprint,
		}
	}
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	#[test]
	fn only_the_state_that_was_shown_is_done() {
		let shown = Removal::new(json!({"name": "Food"}), &json!([1, 2]), None);
		assert!(!shown.done);
		assert_eq!(shown.fingerprint.len(), FINGERPRINT_CHARS);
		let code = shown.fingerprint;
		assert!(Removal::new(json!({"name": "Food"}), &json!([1, 2]), Some(&code)).done);
		assert!(!Removal::new(json!({"name": "Fun"}), &json!([1, 2]), Some(&code)).done);
		assert!(!Removal::new(json!({"name": "Food"}), &json!([1, 3]), Some(&code)).done);
	}
}
