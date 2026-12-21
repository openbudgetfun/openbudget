//! Emailed sign-in codes for email registration and password reset.

use leptoskit_db::Id;
use leptoskit_db::Timestamp;
use leptoskit_db::table;

/// One emailed code. The code and the token that finishes the flow are
/// stored only as hashes, and `Debug` hides them and the address; the row
/// is used once and expires.
#[table(name = "auth_email_code", index(expires_at))]
#[derive(Clone)]
pub struct AuthEmailCode {
	/// The request ID the client sends back with the code.
	pub id: Id<Self>,
	/// `register` or `reset`.
	pub kind: String,
	/// The normalised address the code was sent to.
	#[db(secret)]
	pub email: String,
	/// Keyed hash of the code, bound to this request and kind.
	#[db(secret)]
	pub code_hash: String,
	/// Wrong and right guesses made so far; at most five are checked.
	pub attempts: i32,
	/// Hash of the token that finishes the flow, set once the code matched.
	#[db(unique, secret)]
	pub finish_hash: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
	pub expires_at: Timestamp,
}

