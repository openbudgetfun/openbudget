//! Entity-scoped reads and civil dates for Books.

use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::Mutex;

use base64::Engine;
use chrono::NaiveDate;
use openbudget_api::Client;
use openbudget_api::Error;
use openbudget_api::ledger::Journal;
use leptoskit::reactive::ArcRwSignal;
use leptoskit::reactive::Update;

pub(crate) const JOURNAL_PAGE_SIZE: usize = 100;

pub(crate) fn stored_date(text: &str) -> Option<NaiveDate> {
	let time = chrono::DateTime::parse_from_rfc3339(text).ok()?;
	(time.offset().local_minus_utc() == 0 && time.time() == chrono::NaiveTime::MIN)
		.then_some(time.date_naive())
}

pub(crate) fn wire_date(day: NaiveDate) -> String {
	format!("{day}T00:00:00.000Z")
}

pub(crate) fn cursor(journal: &Journal) -> Option<String> {
	let date = journal.date.get(..10)?;
	let id = journal.id.as_ref()?;
	Some(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(format!("{date}|{id}")))
}

/// Which book entries the register shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum StatusFilter {
	#[default]
	All,
	Drafts,
	Posted,
}

impl StatusFilter {
	pub(crate) const ALL: [Self; 3] = [Self::All, Self::Drafts, Self::Posted];

	pub(crate) fn label(self) -> &'static str {
		match self {
			Self::All => "All",
			Self::Drafts => "Drafts",
			Self::Posted => "Posted",
		}
	}

	pub(crate) fn keeps(self, journal: &Journal) -> bool {
		match self {
			Self::All => true,
			Self::Drafts => journal.status == "draft",
			Self::Posted => journal.status == "posted",
		}
	}
}

/// What one budget's Book entries hold while the app runs: the pages read
/// so far, and the search and filter, so a chosen entry keeps the register
/// it was chosen from beside it.
#[derive(Clone, Debug, Default)]
pub(crate) struct BooksState {
	/// The entries read so far, newest first, as the server pages them.
	pub(crate) journals: Vec<Journal>,
	/// Whether `journals` holds at least the first page.
	pub(crate) loaded: bool,
	/// Whether the server has more pages after `journals`.
	pub(crate) more: bool,
	pub(crate) query: String,
	pub(crate) filter: StatusFilter,
	/// A new entry started and not yet saved.
	pub(crate) kept: Option<crate::journal_editor::KeptDraft>,
	/// The receipts of each entry whose receipts have been read, by the
	/// entry's id. The server lists receipts per entry only, so Receipts is
	/// built from these.
	pub(crate) receipts: std::collections::BTreeMap<
		String,
		Vec<openbudget_api::receipt::ReceiptSummary>,
	>,
}

impl BooksState {
	/// Replace what was read with `page`, the first page, or add the next.
	pub(crate) fn receive(&mut self, page: Vec<Journal>, append: bool) {
		self.more = page.len() == JOURNAL_PAGE_SIZE;
		if append {
			self.journals.extend(page);
		} else {
			self.journals = page;
		}
		self.loaded = true;
	}

	/// The entries the search and filter keep, in the server's order.
	pub(crate) fn shown(&self) -> Vec<Journal> {
		let trimmed = self.query.trim();
		if trimmed.is_empty() {
			return self
				.journals
				.iter()
				.filter(|journal| self.filter.keeps(journal))
				.cloned()
				.collect();
		}
		let words = trimmed.to_lowercase();
		self.journals
			.iter()
			.filter(|journal| self.filter.keeps(journal))
			.filter(|journal| {
				contains_case_insensitive(&journal.reference, &words)
					|| journal
						.narration
						.as_deref()
						.is_some_and(|note| contains_case_insensitive(note, &words))
					|| journal
						.date
						.get(..10)
						.is_some_and(|day| day.contains(&words))
			})
			.cloned()
			.collect()
	}
}

fn contains_case_insensitive(haystack: &str, needle_lower: &str) -> bool {
	if needle_lower.is_empty() {
		return true;
	}
	if haystack.is_ascii() && needle_lower.is_ascii() {
		let needle = needle_lower.as_bytes();
		return haystack
			.as_bytes()
			.windows(needle.len())
			.any(|window| window.eq_ignore_ascii_case(needle));
	}
	haystack.to_lowercase().contains(needle_lower)
}

/// [`BooksState`] for each budget, kept for the session.
#[derive(Clone, Default)]
pub(crate) struct BooksMemory(Arc<Mutex<HashMap<String, ArcRwSignal<BooksState>>>>);

impl BooksMemory {
	pub(crate) fn for_budget(&self, id: &str) -> ArcRwSignal<BooksState> {
		self.0
			.lock()
			.expect("books lock poisoned")
			.entry(id.to_owned())
			.or_default()
			.clone()
	}

	/// Forget every budget's entries; the search and filter go with them.
	pub(crate) fn clear(&self) {
		self.0.lock().expect("books lock poisoned").clear();
	}

	/// Keep the first page another screen read, so an entry saved since the
	/// register was read is listed beside it. When more pages were read,
	/// those stay, and only the entries they lack are added in date order.
	pub(crate) fn offer(&self, id: &str, page: &[Journal]) {
		self.for_budget(id).update(|state| {
			if !state.loaded || state.journals.len() <= JOURNAL_PAGE_SIZE {
				state.receive(page.to_vec(), false);
				return;
			}
			let existing: HashSet<Option<&str>> = state
				.journals
				.iter()
				.map(|kept| kept.id.as_deref())
				.collect();
			let missing: Vec<Journal> = page
				.iter()
				.filter(|journal| !existing.contains(&journal.id.as_deref()))
				.cloned()
				.collect();
			if !missing.is_empty() {
				state.journals.extend(missing);
				// Newest first, as the server pages them; a stable sort keeps
				// the server's order within a day.
				state
					.journals
					.sort_by(|a, b| b.date.get(..10).cmp(&a.date.get(..10)));
			}
		});
	}
}

impl crate::services::session::SessionSlot for BooksMemory {
	fn on_sign_out(&self) {
		self.clear();
	}
}

impl crate::services::session::Session {
	pub(crate) fn books_memory(&self) -> BooksMemory {
		self.slot()
	}
}

/// There is no journal-by-ID endpoint. Find the header in the entity before
/// requesting its lines, since one signed-in user can own more than one entity.
pub(crate) async fn find_journal(
	client: &Client,
	token: &str,
	entity_id: &str,
	journal_id: &str,
) -> Result<Option<Journal>, Error> {
	find_journal_keeping(client, token, entity_id, journal_id, |_| {}).await
}

/// [`find_journal`], handing the first page it reads to `first_page`, so the
/// register beside the entry needs no request of its own.
pub(crate) async fn find_journal_keeping(
	client: &Client,
	token: &str,
	entity_id: &str,
	journal_id: &str,
	first_page: impl FnOnce(&[Journal]),
) -> Result<Option<Journal>, Error> {
	let mut next = None;
	let mut seen = HashSet::new();
	let mut first_page = Some(first_page);

	loop {
		let page = client.journals(token, entity_id, next.as_deref()).await?;

		if page.iter().any(|journal| journal.entity_id != entity_id) {
			return Err(Error::InvalidPayload);
		}
		if let Some(keep) = first_page.take() {
			keep(&page);
		}

		if let Some(journal) = page
			.iter()
			.find(|journal| journal.id.as_deref() == Some(journal_id))
		{
			return Ok(Some(journal.clone()));
		}

		if page.len() < JOURNAL_PAGE_SIZE {
			return Ok(None);
		}

		let after = page.last().and_then(cursor).ok_or(Error::InvalidPayload)?;
		if !seen.insert(after.clone()) {
			return Err(Error::InvalidPayload);
		}

		next = Some(after);
	}
}

#[cfg(test)]
mod tests {
	use leptoskit::reactive::GetUntracked;

	use super::*;

	fn journal(id: &str, status: &str, date: &str, reference: &str, note: Option<&str>) -> Journal {
		Journal {
			id: Some(id.to_owned()),
			entity_id: "book".to_owned(),
			date: format!("{date}T00:00:00.000Z"),
			reference: reference.to_owned(),
			narration: note.map(str::to_owned),
			status: status.to_owned(),
			source: "manual".to_owned(),
			reversal_of_journal_id: None,
			base_total_minor: None,
			debit_account_names: None,
			credit_account_names: None,
			receipt_expected: None,
		}
	}

	fn shown(query: &str, filter: StatusFilter) -> Vec<String> {
		let state = BooksState {
			journals: vec![
				journal("a", "posted", "2026-11-30", "INV-7", Some("Client fee")),
				journal("b", "draft", "2026-11-15", "", Some("New laptop")),
				journal("c", "posted", "2026-10-01", "RENT-10", None),
			],
			loaded: true,
			query: query.to_owned(),
			filter,
			..BooksState::default()
		};
		state
			.shown()
			.into_iter()
			.filter_map(|journal| journal.id)
			.collect()
	}

	#[test]
	fn a_page_read_beside_an_entry_lists_entries_saved_since_and_keeps_the_search() {
		let memory = BooksMemory::default();
		let first = vec![journal("a", "posted", "2026-11-30", "INV-7", None)];
		memory.offer("book", &first);
		memory
			.for_budget("book")
			.update(|state| state.query = "inv".to_owned());
		let saved = journal("new", "draft", "2026-12-03", "", Some("Receipt"));
		memory.offer("book", &[saved.clone(), first[0].clone()]);
		let state = memory.for_budget("book").get_untracked();
		let ids: Vec<_> = state.journals.iter().filter_map(|j| j.id.clone()).collect();
		assert_eq!(ids, ["new", "a"]);
		assert_eq!(state.query, "inv");

		// With more pages read, those stay and the new entry joins by date.
		let pages: Vec<_> = (0..JOURNAL_PAGE_SIZE + 1)
			.map(|day| journal(&format!("old{day}"), "posted", "2026-01-01", "", None))
			.collect();
		memory
			.for_budget("book")
			.update(|state| state.journals = pages.clone());
		memory.offer("book", &[saved, pages[0].clone()]);
		let state = memory.for_budget("book").get_untracked();
		assert_eq!(state.journals.len(), JOURNAL_PAGE_SIZE + 2);
		assert_eq!(state.journals[0].id.as_deref(), Some("new"));
		assert_eq!(state.journals[1].id.as_deref(), Some("old0"));
	}

	#[test]
	fn the_filter_keeps_drafts_or_posted_entries_in_server_order() {
		assert_eq!(shown("", StatusFilter::All), ["a", "b", "c"]);
		assert_eq!(shown("", StatusFilter::Drafts), ["b"]);
		assert_eq!(shown("", StatusFilter::Posted), ["a", "c"]);
	}

	#[test]
	fn the_search_reads_reference_note_and_day_in_any_case_and_trims_its_words() {
		for (query, expected) in [
			("inv-7", &["a"][..]),
			("  LAPTOP ", &["b"][..]),
			("rent", &["c"][..]),
			("2026-1", &["a", "b", "c"][..]),
			("2026-11-15", &["b"][..]),
			// The stored time is not part of the day.
			("00:00", &[][..]),
			("nothing", &[][..]),
		] {
			assert_eq!(shown(query, StatusFilter::All), expected, "{query:?}");
		}
		assert_eq!(shown("2026-1", StatusFilter::Posted), ["a", "c"]);
		assert!(shown("laptop", StatusFilter::Posted).is_empty());
	}
}

pub(crate) fn refusal(error: &super::session::SessionError) -> Option<&'static str> {
	use openbudget_api::ledger::BooksIssue;
	use openbudget_messages::En;
	use openbudget_messages::Messages;
	let super::session::SessionError::Request(Error::Server {
		exception: Some(openbudget_api::ServerException::Books(reason)),
		..
	}) = error
	else {
		return None;
	};
	Some(match reason {
		BooksIssue::InvoiceState => En.books_error_invoice_state(),
		BooksIssue::Series => En.books_error_series(),
		BooksIssue::VatNumber => En.books_error_vat_number(),
		BooksIssue::Colour => En.books_error_colour(),
		BooksIssue::InvoiceLine => En.books_error_invoice_line(),
		BooksIssue::LineLimit => En.books_error_line_limit(),
		BooksIssue::PaymentLink => En.books_error_payment_link(),
		BooksIssue::Pdf => En.books_error_pdf(),
		BooksIssue::Currency => En.books_error_currency(),
		BooksIssue::Rate => En.books_error_rate(),
		BooksIssue::Calendar => En.books_error_calendar(),
		BooksIssue::AmountLimit => En.books_error_amount_limit(),
		BooksIssue::MissingLines => En.books_error_missing_lines(),
		BooksIssue::InvalidEmail => En.books_missing_email(),
		BooksIssue::Name => En.books_name_missing(),
		BooksIssue::Range => En.books_field_range(),
		BooksIssue::Locked => En.books_issue_locked(),
		BooksIssue::BooksLocked => En.books_issue_books_locked(),
		BooksIssue::JournalLocked => En.books_issue_journal_locked(),
		BooksIssue::Archived => En.books_issue_archived(),
		BooksIssue::Code => En.books_issue_code(),
		BooksIssue::Structural => En.books_issue_structural(),
		BooksIssue::Linked => En.books_issue_linked(),
		BooksIssue::Chart => En.books_issue_chart(),
		BooksIssue::Email => En.books_issue_email(),
		BooksIssue::EmailDelivery => En.invoices_email_failed(),
		BooksIssue::Address => En.books_issue_address(),
		BooksIssue::Details => En.books_issue_details(),
		BooksIssue::Missing => En.books_issue_missing(),
		BooksIssue::Due => En.books_issue_due(),
		BooksIssue::Payment => En.books_issue_payment(),
		BooksIssue::Void => En.books_issue_void(),
		BooksIssue::Number => En.books_issue_number(),
		BooksIssue::Logo => En.books_issue_logo(),
		BooksIssue::Country => En.books_issue_country(),
		BooksIssue::BankChanged => En.books_issue_bank_changed(),
		BooksIssue::Booked => En.books_issue_booked(),
		BooksIssue::Register => En.books_issue_register(),
		BooksIssue::Imported => En.books_issue_imported(),
		BooksIssue::Fx => En.books_issue_fx(),
		BooksIssue::Transfer => En.books_issue_transfer(),
		BooksIssue::Split => En.books_issue_split(),
		BooksIssue::Category => En.books_issue_category(),
		BooksIssue::Control => En.books_issue_control(),
		BooksIssue::Account => En.books_issue_account(),
		BooksIssue::Manual => En.books_issue_manual(),
		BooksIssue::Reversed => En.books_issue_reversed(),
		BooksIssue::Journal => En.books_issue_journal(),
	})
}

/// The summary carries the caller’s role. An entity alone establishes only
/// ownership. Missing, archived and unknown memberships never grant writes.
pub(crate) fn access(id: &str) -> Result<(), &'static str> {
	use leptoskit::prelude::*;
	use openbudget_api::EntityRole;
	use openbudget_messages::En;
	use openbudget_messages::Messages;
	let session = super::session::current().ok_or(En.books_read_only())?;
	if let Some(entity) = session.budget_entity(id) {
		if entity.archived_at.is_some() {
			return Err(En.books_issue_archived());
		}
		if session.is_account(&entity.owner_id) {
			return Ok(());
		}
	}
	let key = ("books-access", id, session.generation());
	let result = crate::remember_keyed(&key, || Err(En.books_checking()));
	let id = id.to_owned();
	crate::remember_keyed(&("check", key), move || {
		super::tasks::spawn(async move {
			let response = session
				.request(|client, token| async move { client.list_entity_summaries(&token).await })
				.await;
			let access = match response {
				Ok(rows)
					if rows.iter().any(|s| {
						s.entity.id.as_ref() == Some(&id)
							&& s.entity.archived_at.is_none()
							&& (session.is_account(&s.entity.owner_id)
								|| matches!(
									s.role,
									Some(EntityRole::Admin | EntityRole::Accountant)
								))
					}) =>
				{
					Ok(())
				}
				Ok(_) => Err(En.books_read_only()),
				Err(_) => Err(En.books_access_failed()),
			};
			let _ = result.try_set(access);
		});
	});
	result.get()
}
