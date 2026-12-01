//! Entity-scoped reads and civil dates for Books.

use std::collections::HashSet;

use base64::Engine;
use chrono::NaiveDate;
use openbudget_serverpod_client::Client;
use openbudget_serverpod_client::Error;
use openbudget_serverpod_client::ledger::Journal;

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

/// There is no journal-by-ID endpoint. Find the header in the entity before
/// requesting its lines, since one signed-in user can own more than one entity.
pub(crate) async fn find_journal(
	client: &Client,
	token: &str,
	entity_id: &str,
	journal_id: &str,
) -> Result<Option<Journal>, Error> {
	let mut next = None;
	let mut seen = HashSet::new();

	loop {
		let page = client.journals(token, entity_id, next.as_deref()).await?;

		if page.iter().any(|journal| journal.entity_id != entity_id) {
			return Err(Error::InvalidPayload);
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
