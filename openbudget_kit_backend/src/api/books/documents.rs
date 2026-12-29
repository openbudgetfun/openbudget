//! A budget's kept documents: naming them, forgetting them, attaching them
//! to transactions and accounts, and suggesting the transaction a document
//! probably belongs to.
//!
//! Nothing is attached without the person's say: a suggestion only names
//! transactions, and `link` records the one they accept.

use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::LazyLock;

use openbudget_db::HISTORY;
use openbudget_db::Payee;
use openbudget_db::Read;
use regex::Regex;

use super::receipts::extract;
use super::receipts::kept;
use super::receipts::read_entity;
use super::receipts::storage;
use super::receipts::validated_bytes;
use super::receipts::write_entity;
use super::*;

const MAX_LINKS_PER_DOCUMENT: usize = 25;
const MAX_ATTACHED_LISTED: u64 = 50;
const MAX_SUGGESTIONS: usize = 3;
const WINDOW_DAYS: i64 = 10;
const UNDATED_DAYS: i64 = 45;
const CANDIDATE_LIMIT: u64 = 400;

/// Every document call needs the editor's role, as before: a viewer sees
/// Documents through `receipt/listInbox` only.
const ROLE: RoleLevel = RoleLevel::Editor;

pub(super) async fn dispatch(state: &BackendState, user: User, m: &str, v: &Value) -> Outcome<Value> {
	match m {
		"rename" => {
			let eid = id(v, "entityId")?;
			let did = id(v, "documentId")?;
			let title = super::receipts::document_title(&v["title"])?;
			let (tx, _) = write_entity(state, user, eid, ROLE, false).await?;
			let mut row = kept(&tx, eid, did).await?;
			row.title = title;
			row.save(&tx).await?;
			let counts = link_counts(&tx, eid, &[row.id]).await?;
			tx.commit().await?;
			Ok(super::receipts::inbox_summary(&row, &counts))
		}
		"delete" => {
			let eid = id(v, "entityId")?;
			let did = id(v, "documentId")?;
			let (tx, _) = write_entity(state, user, eid, ROLE, false).await?;
			let row = kept(&tx, eid, did).await?;
			// The row, its links and its stored objects go together.
			DocumentLink::query()
				.filter(|l| l.document_id.eq(row.id))
				.delete(&tx)
				.await?;
			storage::remove(&tx, &storage::every_path(&row)).await?;
			row.destroy(&tx).await?;
			tx.commit().await?;
			Ok(Value::Null)
		}
		"link" => link(state, user, v).await,
		"unlink" => {
			let eid = id(v, "entityId")?;
			let lid: Id<DocumentLink> = id(v, "linkId")?;
			let (tx, _) = write_entity(state, user, eid, ROLE, false).await?;
			let row = DocumentLink::query()
				.filter(|l| l.id.eq(lid) & l.entity_id.eq(eid))
				.first(&tx)
				.await?
				.ok_or_else(|| Error::not_found("Attachment not found."))?;
			row.destroy(&tx).await?;
			tx.commit().await?;
			Ok(Value::Null)
		}
		"listLinks" => {
			let eid = id(v, "entityId")?;
			read_entity(state, user, eid, ROLE, false).await?;
			let row = kept(&state.db, eid, id(v, "documentId")?).await?;
			let links = DocumentLink::query()
				.filter(|l| l.entity_id.eq(eid) & l.document_id.eq(row.id))
				.order_by(|l| l.created_at.asc())
				.order_by(|l| l.id.asc())
				.limit(MAX_LINKS_PER_DOCUMENT as u64)
				.all(&state.db)
				.await?;
			Ok(json!(views(&state.db, eid, &links).await?))
		}
		"listForTransaction" | "listForAccount" => {
			let eid = id(v, "entityId")?;
			read_entity(state, user, eid, ROLE, false).await?;
			let query = DocumentLink::query().filter(|l| l.entity_id.eq(eid));
			let query = if m == "listForTransaction" {
				let tid: Id<Transaction> = id(v, "transactionId")?;
				transaction_in(&state.db, eid, tid).await?;
				query.filter(|l| l.transaction_id.eq(Some(tid)))
			} else {
				let aid: Id<Account> = id(v, "accountId")?;
				account_in(&state.db, eid, aid).await?;
				query.filter(|l| l.account_id.eq(Some(aid)))
			};
			let links = query
				.order_by(|l| l.created_at.asc())
				.order_by(|l| l.id.asc())
				.limit(MAX_ATTACHED_LISTED)
				.all(&state.db)
				.await?;
			let mut ids = Vec::new();
			for link in &links {
				if !ids.contains(&link.document_id) {
					ids.push(link.document_id);
				}
			}
			if ids.is_empty() {
				return Ok(json!([]));
			}
			let documents: HashMap<_, _> = ReceiptAttachment::query()
				.filter(|r| {
					r.id.in_list(ids.clone())
						& r.entity_id.eq(eid)
						& r.inbox_upload.eq(true)
						& r.inbox_kept_at.is_not_null()
				})
				.all(&state.db)
				.await?
				.into_iter()
				.map(|r| (r.id, r))
				.collect();
			let rows: Vec<_> = ids.iter().filter_map(|k| documents.get(k).cloned()).collect();
			super::receipts::summaries(&state.db, eid, &rows).await
		}
		"suggest" => Box::pin(suggest(state, user, v)).await,
		_ => Err(Error::not_found(format!("Unknown document method: {m}"))),
	}
}

async fn link(state: &BackendState, user: User, v: &Value) -> Outcome<Value> {
	let eid = id(v, "entityId")?;
	let did = id(v, "documentId")?;
	let tid: Option<Id<Transaction>> = optional(v, "transactionId")?;
	let aid: Option<Id<Account>> = optional(v, "accountId")?;
	if tid.is_some() == aid.is_some() {
		return Err(Error::validation(
			"Attach a document to one transaction or one account.",
		));
	}
	let suggested = v["suggested"].as_bool().unwrap_or(false);
	let (tx, _) = write_entity(state, user, eid, ROLE, false).await?;
	kept(&tx, eid, did).await?;
	// Both sides of a link belong to this budget; an id from another budget
	// answers as missing, exactly like a missing one.
	if let Some(tid) = tid {
		Transaction::query()
			.filter(|t| t.id.eq(tid) & t.entity_id.eq(eid))
			.first(&tx)
			.await?
			.ok_or_else(|| Error::not_found("Transaction not found."))?;
	}
	if let Some(aid) = aid {
		Account::query()
			.filter(|a| a.id.eq(aid) & a.entity_id.eq(eid))
			.first(&tx)
			.await?
			.ok_or_else(|| Error::not_found("Account not found."))?;
	}
	let links = DocumentLink::query()
		.filter(|l| l.document_id.eq(did))
		.all(&tx)
		.await?;
	let row = if let Some(existing) = links
		.iter()
		.find(|l| l.transaction_id == tid && l.account_id == aid)
	{
		// Attaching twice returns the first link.
		existing.clone()
	} else if links.len() >= MAX_LINKS_PER_DOCUMENT {
		return Err(Error::validation(format!(
			"This document is attached to {MAX_LINKS_PER_DOCUMENT} things already."
		)));
	} else {
		NewDocumentLink {
			entity_id: eid,
			document_id: did,
			transaction_id: tid,
			account_id: aid,
			suggested,
		}
		.insert(&tx)
		.await?
	};
	let view = views(&tx, eid, std::slice::from_ref(&row)).await?;
	tx.commit().await?;
	view.into_iter()
		.next()
		.ok_or_else(|| Error::not_found("Attachment not found."))
}

/// Removes the document links of transactions being deleted, inside the
/// caller's transaction, as the earlier server's cascade did. The kept
/// documents stay in the inbox.
pub(crate) async fn unlink_for_transactions(tx: &Tx, eid: Id<Entity>, ids: &[Id<Transaction>]) -> Outcome<()> {
	if ids.is_empty() {
		return Ok(());
	}
	DocumentLink::query()
		.filter(|l| l.entity_id.eq(eid) & l.transaction_id.in_list(ids.to_vec()))
		.delete(tx)
		.await?;
	Ok(())
}

/// Removes the document links of an account being deleted, both those
/// naming the account and those naming one of its transactions, inside the
/// caller's transaction, as the earlier server's cascade did. The kept
/// documents stay in the inbox. The household account delete calls this
/// before the account's rows go.
pub(crate) async fn unlink_for_account(tx: &Tx, eid: Id<Entity>, account: Id<Account>) -> Outcome<()> {
	let ids: Vec<Id<Transaction>> = Transaction::query()
		.filter(|t| t.entity_id.eq(eid) & t.account_id.eq(account))
		.all(tx)
		.await?
		.into_iter()
		.map(|t| t.id)
		.collect();
	for chunk in ids.chunks(400) {
		unlink_for_transactions(tx, eid, chunk).await?;
	}
	DocumentLink::query()
		.filter(|l| l.entity_id.eq(eid) & l.account_id.eq(Some(account)))
		.delete(tx)
		.await?;
	Ok(())
}

/// The links whose transaction or account still exists in this budget.
///
/// Links carry no foreign key to their target here, so a link left behind
/// by a deleted transaction or account counts for nothing and is never
/// shown, as the earlier server's cascade made sure. Transaction and
/// account deletes remove theirs (`unlink_for_transactions`,
/// `unlink_for_account`); this keeps reads right for rows from before.
async fn live(
	db: &impl Read,
	eid: Id<Entity>,
	links: &[DocumentLink],
) -> Outcome<(HashMap<Id<Transaction>, Transaction>, HashMap<Id<Account>, Account>)> {
	let tids: Vec<_> = links.iter().filter_map(|l| l.transaction_id).collect();
	let transactions: HashMap<_, _> = if tids.is_empty() {
		HashMap::new()
	} else {
		Transaction::query()
			.filter(|t| t.id.in_list(tids) & t.entity_id.eq(eid))
			.all(db)
			.await?
			.into_iter()
			.map(|t| (t.id, t))
			.collect()
	};
	let mut aids: Vec<_> = links.iter().filter_map(|l| l.account_id).collect();
	aids.extend(transactions.values().map(|t| t.account_id));
	aids.sort();
	aids.dedup();
	let accounts: HashMap<_, _> = if aids.is_empty() {
		HashMap::new()
	} else {
		Account::query()
			.filter(|a| a.id.in_list(aids) & a.entity_id.eq(eid))
			.all(db)
			.await?
			.into_iter()
			.map(|a| (a.id, a))
			.collect()
	};
	Ok((transactions, accounts))
}

fn is_live(
	link: &DocumentLink,
	transactions: &HashMap<Id<Transaction>, Transaction>,
	accounts: &HashMap<Id<Account>, Account>,
) -> bool {
	match (link.transaction_id, link.account_id) {
		(Some(t), _) => transactions.contains_key(&t),
		(None, Some(a)) => accounts.contains_key(&a),
		(None, None) => false,
	}
}

/// How many live things each of `ids` is attached to.
pub(super) async fn link_counts(
	db: &impl Read,
	eid: Id<Entity>,
	ids: &[Id<ReceiptAttachment>],
) -> Outcome<HashMap<Id<ReceiptAttachment>, usize>> {
	if ids.is_empty() {
		return Ok(HashMap::new());
	}
	let links = DocumentLink::query()
		.filter(|l| l.entity_id.eq(eid) & l.document_id.in_list(ids.to_vec()))
		.all(db)
		.await?;
	let (transactions, accounts) = live(db, eid, &links).await?;
	let mut counts = HashMap::new();
	for link in links
		.iter()
		.filter(|l| is_live(l, &transactions, &accounts))
	{
		*counts.entry(link.document_id).or_default() += 1;
	}
	Ok(counts)
}

async fn payees(
	db: &impl Read,
	eid: Id<Entity>,
	rows: impl Iterator<Item = &Transaction>,
) -> Outcome<HashMap<Id<Payee>, String>> {
	let mut ids: Vec<_> = rows.filter_map(|t| t.payee_id).collect();
	ids.sort();
	ids.dedup();
	if ids.is_empty() {
		return Ok(HashMap::new());
	}
	Ok(Payee::query()
		.filter(|p| p.id.in_list(ids) & p.entity_id.eq(eid))
		.all(db)
		.await?
		.into_iter()
		.map(|p| (p.id, p.name))
		.collect())
}

/// The payee, else the description, else the account's name.
fn label(row: &Transaction, payees: &HashMap<Id<Payee>, String>, account: Option<&Account>) -> String {
	if let Some(payee) = row.payee_id.and_then(|id| payees.get(&id)) {
		return payee.clone();
	}
	if !row.description.trim().is_empty() {
		return row.description.trim().to_owned();
	}
	account.map(|a| a.name.clone()).unwrap_or_default()
}

/// What each link is attached to, with enough to name it in a list.
async fn views(db: &impl Read, eid: Id<Entity>, links: &[DocumentLink]) -> Outcome<Vec<Value>> {
	let (transactions, accounts) = live(db, eid, links).await?;
	let payees = payees(db, eid, transactions.values()).await?;
	let mut out = Vec::new();
	for link in links {
		if let Some(tid) = link.transaction_id {
			let Some(row) = transactions.get(&tid) else {
				continue;
			};
			let account = accounts.get(&row.account_id);
			out.push(json!({
				"id": link.id.to_string(),
				"documentId": link.document_id.to_string(),
				"transactionId": tid.to_string(),
				"accountId": null,
				"label": label(row, &payees, account),
				"date": row.date.to_rfc3339(),
				"amountMinor": row.amount_minor,
				"currencyCode": account.map(|a| a.currency_code.clone()),
				"suggested": link.suggested,
			}));
		} else if let Some(account) = link.account_id.and_then(|a| accounts.get(&a)) {
			out.push(json!({
				"id": link.id.to_string(),
				"documentId": link.document_id.to_string(),
				"transactionId": null,
				"accountId": account.id.to_string(),
				"label": account.name,
				"date": null,
				"amountMinor": null,
				"currencyCode": null,
				"suggested": link.suggested,
			}));
		}
	}
	Ok(out)
}

/// Reads a document once and names the transactions it probably belongs to.
///
/// Later calls reuse what the first read found, even when it found nothing;
/// a reading that failed for a passing reason (see `retryable`) is retried.
/// Transactions the document is already attached to are left out.
async fn suggest(state: &BackendState, user: User, v: &Value) -> Outcome<Value> {
	let eid = id(v, "entityId")?;
	let e = read_entity(state, user, eid, ROLE, false).await?;
	let mut row = kept(&state.db, eid, id(v, "documentId")?).await?;
	let bytes = validated_bytes(&state.db, &row).await?;
	if !row.read {
		let Some(slot) = extract::Slot::take(&extract::ACTIVE_READS) else {
			return Err(Error::validation("Reading is busy. Try again in a moment."));
		};
		let read = extract::extract_receipt(bytes, &row.mime_type, &e.base_currency_code).await;
		drop(slot);
		let read = match read {
			Ok(read) => Some(read),
			// Nothing was learned about the document: leave it unread so a
			// later call reads it again, and answer with nothing found.
			Err(error) if retryable(&error) => {
				return Ok(json!({
					"supplier": null,
					"date": null,
					"totalMinor": null,
					"currencyCode": null,
					"suggestions": [],
				}));
			}
			Err(_) => None,
		};
		row.read = true;
		row.read_date = read
			.as_ref()
			.and_then(|r| r.date.as_deref())
			.and_then(|d| d.parse::<NaiveDate>().ok())
			.map(|d| d.and_time(chrono::NaiveTime::MIN).and_utc());
		if let Some(read) = read {
			row.review = Some(Json(json!(super::receipts::Review {
				supplier: read.supplier.map(|s| extract::clip(&s, 200)),
				currency_code: read.currency_code,
				net_minor: read.net_minor,
				tax_minor: read.tax_minor,
				total_minor: read.total_minor,
				lines: None,
			})));
		}
		row.save(&state.db).await?;
	}

	let review = row.review.as_ref().map(|j| &j.0);
	let text = |k: &str| review.and_then(|r| r[k].as_str()).map(str::to_owned);
	let supplier = text("supplier");
	let currency = text("currencyCode");
	let total = review.and_then(|r| r["totalMinor"].as_i64());
	let suggestions = if total.is_none() && supplier.is_none() {
		vec![]
	} else {
		suggestions(
			&state.db,
			eid,
			row.id,
			Reading {
				date: row.read_date,
				total_minor: total,
				currency_code: currency.as_deref(),
				supplier: supplier.as_deref(),
			},
			Utc::now(),
		)
		.await?
	};
	Ok(json!({
		"supplier": supplier,
		"date": row.read_date.map(|d| d.to_rfc3339()),
		"totalMinor": total,
		"currencyCode": currency,
		"suggestions": suggestions,
	}))
}

/// A reading that failed for a reason outside the document (out of time,
/// or this server cannot recognise its kind of page yet) says nothing about
/// it and is tried again. A document that is itself unreadable (wrong type,
/// too large, a damaged or empty PDF) is marked read once, as before.
/// Whether a later try can succeed. `ExtractionError` carries only its
/// message, so this reads the message.
fn retryable(error: &extract::ExtractionError) -> bool {
	["Receipt recognition timed out", "Receipt recognition is unavailable"]
		.iter()
		.any(|p| error.0.starts_with(p))
}

/// What a suggestion pass read from one document.
#[derive(Clone, Copy)]
pub(crate) struct Reading<'a> {
	pub date: Option<Day>,
	pub total_minor: Option<i64>,
	pub currency_code: Option<&'a str>,
	pub supplier: Option<&'a str>,
}

async fn suggestions(
	db: &impl Read,
	eid: Id<Entity>,
	did: Id<ReceiptAttachment>,
	reading: Reading<'_>,
	today: Day,
) -> Outcome<Vec<Value>> {
	let (from, to) = match reading.date {
		None => (
			today - Duration::days(UNDATED_DAYS),
			today + Duration::days(1),
		),
		Some(date) => (
			date - Duration::days(WINDOW_DAYS),
			date + Duration::days(WINDOW_DAYS),
		),
	};
	let candidates = Transaction::query()
		.filter(|t| {
			t.entity_id.eq(eid)
				& t.date.gte(from)
				& t.date.lte(to)
				& t.kind
					.in_list(vec!["standard".to_owned(), HISTORY.to_owned()])
		})
		.order_by(|t| t.date.desc())
		.order_by(|t| t.id.desc())
		.limit(CANDIDATE_LIMIT)
		.all(db)
		.await?;
	if candidates.is_empty() {
		return Ok(vec![]);
	}
	let linked: HashSet<Id<Transaction>> = DocumentLink::query()
		.filter(|l| l.document_id.eq(did))
		.all(db)
		.await?
		.into_iter()
		.filter_map(|l| l.transaction_id)
		.collect();
	let mut aids: Vec<_> = candidates.iter().map(|t| t.account_id).collect();
	aids.sort();
	aids.dedup();
	let accounts: HashMap<_, _> = Account::query()
		.filter(|a| a.id.in_list(aids) & a.entity_id.eq(eid))
		.all(db)
		.await?
		.into_iter()
		.map(|a| (a.id, a))
		.collect();
	let payees = payees(db, eid, candidates.iter()).await?;
	let mut scored = Vec::new();
	for row in &candidates {
		if linked.contains(&row.id) {
			continue;
		}
		let Some(account) = accounts.get(&row.account_id) else {
			continue;
		};
		let mut names: Vec<&str> = Vec::new();
		if let Some(payee) = row.payee_id.and_then(|id| payees.get(&id)) {
			names.push(payee);
		}
		names.push(&row.description);
		let Some(found) = score_match(reading, row.amount_minor, &account.currency_code, row.date, &names) else {
			continue;
		};
		scored.push((
			found,
			json!({
				"transactionId": row.id.to_string(),
				"label": label(row, &payees, Some(account)),
				"date": row.date.to_rfc3339(),
				"amountMinor": row.amount_minor,
				"currencyCode": account.currency_code,
				"amountMatches": found.amount_matches,
				"daysApart": found.days_apart,
				"nameMatches": found.name_matches,
			}),
		));
	}
	scored.sort_by(|(a, _), (b, _)| {
		b.score
			.cmp(&a.score)
			.then(a.days_apart.unwrap_or(999).cmp(&b.days_apart.unwrap_or(999)))
	});
	Ok(scored
		.into_iter()
		.take(MAX_SUGGESTIONS)
		.map(|(_, view)| view)
		.collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Match {
	pub score: i32,
	pub amount_matches: bool,
	pub days_apart: Option<i64>,
	pub name_matches: bool,
}

/// How well one transaction fits what was read, or `None` when it is not
/// worth suggesting.
///
/// An exact amount in the same currency is the strongest sign, then the
/// supplier's name in the payee or description, then a close date. A name
/// alone needs a date within a few days; a date alone is never enough.
pub(crate) fn score_match(
	reading: Reading<'_>,
	amount_minor: i64,
	account_currency_code: &str,
	date: Day,
	names: &[&str],
) -> Option<Match> {
	let amount_matches = reading.total_minor.is_some_and(|total| {
		total > 0
			&& amount_minor.checked_abs() == Some(total)
			&& reading
				.currency_code
				.is_none_or(|code| code == account_currency_code)
	});
	let days_apart = reading
		.date
		.map(|document| (date - document).num_days().abs());
	let name_matches = reading
		.supplier
		.is_some_and(|supplier| names_match(supplier, names));
	let close = days_apart.is_some_and(|days| days <= 3);
	if !amount_matches && !(name_matches && close) {
		return None;
	}
	let mut score = 0;
	if amount_matches {
		score += 6;
	}
	if name_matches {
		score += 3;
	}
	score += match days_apart {
		Some(0) => 3,
		Some(1..=3) => 2,
		Some(4..=7) => 1,
		_ => 0,
	};
	Some(Match {
		score,
		amount_matches,
		days_apart,
		name_matches,
	})
}

static WORD_BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}]+").unwrap());
const IGNORED: [&str; 14] = [
	"ltd", "limited", "plc", "inc", "llc", "gmbh", "the", "and", "store", "stores", "receipt",
	"invoice", "card", "payment",
];

fn words(text: &str) -> Vec<String> {
	WORD_BREAK
		.split(&text.to_lowercase())
		.filter(|w| !w.is_empty() && !IGNORED.contains(w))
		.map(str::to_owned)
		.collect()
}

/// True when a word of at least three letters from `supplier` starts a word
/// in one of `names`, ignoring case: "TESCO STORES 2041" matches "Tesco".
fn names_match(supplier: &str, names: &[&str]) -> bool {
	let wanted: HashSet<String> = words(supplier)
		.into_iter()
		.filter(|w| extract::utf16_len(w) >= 3)
		.collect();
	if wanted.is_empty() {
		return false;
	}
	names.iter().any(|name| {
		words(name).iter().any(|word| {
			extract::utf16_len(word) >= 3
				&& wanted
					.iter()
					.any(|w| word.starts_with(w.as_str()) || w.starts_with(word.as_str()))
		})
	})
}
