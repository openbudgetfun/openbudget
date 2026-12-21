//! Emailed sign-in codes for email registration and password reset.

use leptoskit_db::Id;
use leptoskit_db::Timestamp;
use leptoskit_db::table;

/// One emailed code. The code and the token that finishes the flow are
/// stored only as hashes, the address only as a keyed hash and sealed, and
/// `Debug` hides them; the row is used once and expires. A newer code for
/// the same address and kind replaces it.
#[table(name = "auth_email_code", index(expires_at), index(email_hash, kind))]
#[derive(Clone)]
pub struct AuthEmailCode {
	/// The request ID the client sends back with the code.
	pub id: Id<Self>,
	/// `register` or `reset`.
	pub kind: String,
	/// Keyed hash of the normalised address the code was sent to.
	#[db(secret)]
	pub email_hash: String,
	/// The normalised address, encrypted, read only to finish the flow.
	#[db(secret)]
	pub email_sealed: String,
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

/// Wrong guesses at emailed codes for one address and kind, across all of
/// its codes, within a window that starts at the first wrong guess. Once the
/// budget is spent no code for that address and kind is checked until the
/// window ends.
#[table(name = "auth_email_guess", unique(email_hash, kind), index(window_ends_at))]
#[derive(Clone)]
pub struct AuthEmailGuess {
	pub id: Id<Self>,
	/// `register` or `reset`.
	pub kind: String,
	/// Keyed hash of the normalised address.
	#[db(secret)]
	pub email_hash: String,
	/// Wrong guesses in the current window.
	pub failures: i32,
	/// When the current window ends and the count starts again.
	pub window_ends_at: Timestamp,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// A Sign in with Apple server-to-server notice already applied, by the
/// hash of its signed payload, kept while a notice that old is still
/// accepted, so the same notice delivered again is answered without being
/// applied again.
#[table(name = "apple_notice", index(expires_at))]
#[derive(Clone)]
pub struct AppleNotice {
	pub id: Id<Self>,
	/// SHA-256 of the signed payload, hex.
	#[db(unique)]
	pub payload_hash: String,
	#[db(created_at)]
	pub created_at: Timestamp,
	/// When a notice issued with it is refused as too old.
	pub expires_at: Timestamp,
}
