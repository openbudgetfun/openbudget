use leptoskit_auth::Account;
use leptoskit_db::{Id, table};

leptoskit_db::packs!(leptoskit_auth);

#[table(name = "books", index(owner_id))]
pub struct Book {
	pub id: Id<Book>,
	pub owner_id: Id<Account>,
	pub details: String,
}

#[table(name = "memberships", unique(book_id,account_id), index(account_id), on_account_merge = keep_survivor)]
pub struct Membership {
	pub id: Id<Membership>,
	pub book_id: Id<Book>,
	pub account_id: Id<Account>,
	pub role: String,
}

#[table(name = "entries", index(book_id, kind))]
pub struct Entry {
	pub id: Id<Entry>,
	pub book_id: Id<Book>,
	pub kind: String,
	pub payload: String,
}

#[table(name = "personal_records", index(account_id, kind))]
pub struct PersonalRecord {
	pub id: Id<PersonalRecord>,
	pub account_id: Id<Account>,
	pub kind: String,
	pub payload: String,
}

// Kept private originals are separate from book JSON. Never load the
// contents into a budget snapshot or a model request.
#[table(name = "book_files", index(book_id))]
pub struct BookFile {
	pub id: Id<BookFile>,
	pub book_id: Id<Book>,
	pub digest: String,
	pub content: Vec<u8>,
}

// These capabilities are ephemeral and excluded from migration and backup replay.
#[table(name = "file_grants", unique(digest), index(expires_unix))]
pub struct FileGrant {
	pub id: Id<FileGrant>,
	pub account_id: Id<Account>,
	pub book_id: Id<Book>,
	pub file_id: Id<BookFile>,
	pub digest: String,
	pub file_digest: String,
	pub expires_unix: i64,
}

leptoskit_db::export_schema!();

#[cfg(feature = "server")]
pub static MIGRATIONS: &[leptoskit_db::Migration] = leptoskit_db::migrations!("../migrations");
