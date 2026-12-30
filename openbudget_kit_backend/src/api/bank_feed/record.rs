//! Keeping what the bank reported, before deciding what it means.

use std::collections::HashMap;
use std::collections::HashSet;

use openbudget_db::NewBankEntry;
use openbudget_db::NewBankFeed;

use super::*;

/// The longest provider id kept, as the register limits its own.
const LONGEST_ID: usize = 255;

fn valid_id(id: &str) -> bool {
	!id.is_empty() && id.chars().count() <= LONGEST_ID && !id.chars().any(char::is_control)
}

fn trimmed(text: Option<String>) -> Option<String> {
	text.map(|text| text.trim().to_owned())
		.filter(|text| !text.is_empty())
}

pub(super) fn midnight(date: NaiveDate) -> Day {
	date.and_time(chrono::NaiveTime::MIN).and_utc()
}

impl Intake {
	/// Keeps what `link` says about one of its bank accounts, and answers its
	/// feed and whether it is the first time it was seen. The account it
	/// feeds, if any, shows the bank's own balance from then on.
	///
	/// # Errors
	///
	/// `ValidationException` when the bank account's currency is not what it
	/// was: its transactions could not share one balance.
	pub(crate) async fn bank_account(
		&mut self,
		link: &Link,
		seen: &BankAccount,
	) -> Result<(BankFeed, bool)> {
		let mut found = BankFeed::query()
			.filter(|f| {
				f.connection_id.eq(Some(link.connection))
					& f.external_id.eq(seen.external_id.clone())
			})
			.first(self.tx())
			.await?;
		if found.is_none() && link.lasting {
			found = BankFeed::query()
				.filter(|f| {
					f.entity_id.eq(self.entity.id)
						& f.provider.eq(link.provider.to_owned())
						& f.connection_id.is_null()
						& f.external_id.eq(seen.external_id.clone())
				})
				.order_by(|f| f.created_at.desc())
				.first(self.tx())
				.await?;
			if let Some(feed) = &mut found {
				feed.connection_id = Some(link.connection);
			}
		}
		let (balance_minor, balance_at) = seen.balance.unzip();
		let Some(mut feed) = found else {
			let feed = NewBankFeed {
				entity_id: self.entity.id,
				provider: link.provider.into(),
				connection_id: Some(link.connection),
				external_id: seen.external_id.clone(),
				account_id: None,
				institution_id: seen.institution,
				name: seen.name.trim().into(),
				kind: seen.kind.into(),
				currency_code: seen.currency_code.clone(),
				balance_minor,
				balance_at,
				aside_minor: seen.aside_minor,
				opens_on: None,
				state: "choose".into(),
				listed: false,
				read_to: None,
				caught_up_at: None,
			}
			.insert(self.tx())
			.await?;
			return Ok((feed, true));
		};
		if feed.currency_code != seen.currency_code {
			return Err(invalid(format!(
				"{} account currency changed.",
				label(link.provider)
			)));
		}
		feed.name = seen.name.trim().into();
		if !seen.kind.is_empty() {
			feed.kind = seen.kind.into();
		}
		feed.institution_id = seen.institution.or(feed.institution_id);
		if seen.balance.is_some() {
			feed.balance_minor = balance_minor;
			feed.balance_at = balance_at;
			feed.aside_minor = seen.aside_minor;
		}
		feed.save(self.tx()).await?;
		self.show_balance(&feed).await?;
		Ok((feed, false))
	}

	/// Notes that the bank's first list of transactions was read to its end.
	pub(crate) async fn listed(&mut self, feed: &mut BankFeed) -> Result<()> {
		if !feed.listed {
			feed.listed = true;
			feed.save(self.tx()).await?;
		}
		Ok(())
	}

	/// Keeps `movements` of `feed`. One already kept takes the bank's newer
	/// figures, and [`Intake::settle`] then carries them to the register.
	pub(crate) async fn record(&mut self, feed: &BankFeed, movements: Vec<Movement>) -> Result<()> {
		// The bank can list one twice in a batch; the later says more.
		let mut latest: HashMap<String, Movement> = HashMap::new();
		let mut order = Vec::new();
		for movement in movements {
			let id = movement.external_id.trim().to_owned();
			if !valid_id(&id) {
				self.skipped += 1;
				continue;
			}
			if latest.insert(id.clone(), movement).is_none() {
				order.push(id);
			}
		}
		let mut known = self.entries(feed.id, &order).await?;
		let mut fresh = Vec::new();
		for id in order {
			let Some(m) = latest.remove(&id) else {
				continue;
			};
			let merchant = trimmed(m.merchant);
			let description = trimmed(Some(m.description))
				.or_else(|| merchant.clone())
				.unwrap_or_else(|| "Bank transaction".into());
			let (date, category) = (midnight(m.date), trimmed(m.category));
			let (original_amount_minor, original_currency_code) = m.original.unzip();
			let Some(mut entry) = known.remove(&id) else {
				if m.amount_minor == 0 {
					self.skipped += 1;
					continue;
				}
				fresh.push(
					NewBankEntry {
						entity_id: self.entity.id,
						feed_id: feed.id,
						external_id: id,
						transaction_id: None,
						state: "new".into(),
						reason: None,
						joined: false,
						date,
						amount_minor: m.amount_minor,
						description,
						merchant,
						category,
						original_amount_minor,
						original_currency_code,
						pending: m.pending,
						removed: false,
						seen_date: None,
						seen_amount_minor: None,
						seen_description: None,
					}
					.into_row(),
				);
				continue;
			};
			let same = entry.date == date
				&& entry.amount_minor == m.amount_minor
				&& entry.description == description
				&& !entry.removed;
			let noted = same
				&& entry.merchant == merchant
				&& entry.category == category
				&& entry.original_amount_minor == original_amount_minor
				&& entry.original_currency_code == original_currency_code
				&& entry.pending == m.pending;
			if noted {
				continue;
			}
			entry.date = date;
			entry.amount_minor = m.amount_minor;
			entry.description = description;
			entry.merchant = merchant;
			entry.category = category;
			entry.original_amount_minor = original_amount_minor;
			entry.original_currency_code = original_currency_code;
			entry.pending = m.pending;
			entry.removed = false;
			if !same {
				reopen(&mut entry);
			}
			entry.save(self.tx()).await?;
		}
		if !fresh.is_empty() {
			openbudget_db::insert_many_fast(self.tx(), fresh).await?;
		}
		Ok(())
	}

	/// Notes that the bank took back the transactions `ids`, on whichever of
	/// `feeds` has them. The register row stays, at zero.
	pub(crate) async fn withdraw(&mut self, feeds: &[Id<BankFeed>], ids: &[String]) -> Result<()> {
		for &feed in feeds {
			for mut entry in self.entries(feed, ids).await?.into_values() {
				if entry.removed {
					continue;
				}
				entry.removed = true;
				reopen(&mut entry);
				entry.save(self.tx()).await?;
			}
		}
		Ok(())
	}

	async fn entries(
		&self,
		feed: Id<BankFeed>,
		ids: &[String],
	) -> Result<HashMap<String, BankEntry>> {
		let mut found = HashMap::new();
		let unique: Vec<String> = ids
			.iter()
			.cloned()
			.collect::<HashSet<_>>()
			.into_iter()
			.collect();
		for chunk in unique.chunks(CHUNK) {
			for entry in BankEntry::query()
				.filter(|b| b.feed_id.eq(feed) & b.external_id.in_list(chunk.to_vec()))
				.all(self.tx())
				.await?
			{
				found.insert(entry.external_id.clone(), entry);
			}
		}
		Ok(found)
	}
}

/// Marks an entry whose figures moved for [`Intake::settle`]. One the person
/// ignored or deleted stays that way.
fn reopen(entry: &mut BankEntry) {
	match entry.state.as_str() {
		"done" if entry.transaction_id.is_some() => entry.state = "changed".into(),
		"waiting" => {
			entry.state = "new".into();
			entry.reason = None;
		}
		_ => {}
	}
}
