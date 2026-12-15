//! Typed reporting for existing books. Never infer base amounts from today's prices.
use super::*;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use openbudget_db::{Entity, Tx};
use std::collections::HashSet;

pub(super) fn boundary(args: &Value, name: &str) -> Result<Option<DateTime<Utc>>, ApiError> {
	if args[name].is_null() {
		return Ok(None);
	}
	let date = crate::api::budget::parse_timestamp(args[name].as_str().unwrap_or_default())?;
	if date.time() != chrono::NaiveTime::MIN {
		return Err(ApiError::validation("Expected a UTC calendar date."));
	}
	Ok(Some(date))
}

async fn chart(
	tx: &Tx,
	eid: Id<Entity>,
) -> Result<HashMap<Id<LedgerAccount>, LedgerAccount>, ApiError> {
	Ok(LedgerAccount::query()
		.filter(|a| a.entity_id.eq(eid))
		.all(tx)
		.await?
		.into_iter()
		.map(|a| (a.id, a))
		.collect())
}

fn within_book(
	accounts: &HashMap<Id<LedgerAccount>, LedgerAccount>,
	id: Id<LedgerAccount>,
) -> Result<&LedgerAccount, ApiError> {
	accounts
		.get(&id)
		.ok_or_else(|| ApiError::validation("Missing account in this ledger."))
}

pub(super) async fn check_lines(
	state: &BackendState,
	eid: Id<Entity>,
	ids: impl Iterator<Item = Id<LedgerAccount>>,
) -> Result<(), ApiError> {
	let requested: HashSet<_> = ids.collect();
	if requested.is_empty() {
		return Ok(());
	}
	let found = LedgerAccount::query()
		.filter(|a| a.entity_id.eq(eid))
		.all(&state.db)
		.await?;
	if !requested.is_subset(&found.into_iter().map(|a| a.id).collect()) {
		return Err(ApiError::validation("Missing account in this ledger."));
	}
	Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct JournalPageWire {
	#[serde(flatten)]
	journal: JournalWire,
	base_total_minor: i64,
	debit_account_names: Vec<String>,
	credit_account_names: Vec<String>,
	receipt_expected: bool,
}

pub(super) async fn page(
	state: &BackendState,
	eid: Id<Entity>,
	args: &Value,
) -> Result<Vec<JournalPageWire>, ApiError> {
	let bad = || ApiError::validation("Invalid journal cursor.");
	let limit = args
		.get("limit")
		.map_or(Some(100), Value::as_u64)
		.filter(|n| (1..=200).contains(n))
		.ok_or_else(|| ApiError::validation("Invalid journal page size."))?;
	let from = boundary(args, "fromDate")?;
	let until = boundary(args, "toDate")?;
	if matches!((from,until),(Some(a),Some(b)) if a>b) {
		return Err(ApiError::validation("Invalid journal date range."));
	}
	let mut query = Journal::query().filter(|j| j.entity_id.eq(eid));
	if let Some(status) = s_opt(args, "status") {
		query = query.filter(|j| j.status.eq(status.to_owned()));
	}
	if let Some(date) = from {
		query = query.filter(|j| j.date.gte(date));
	}
	if let Some(date) = until {
		query = query.filter(|j| j.date.lte(date));
	}
	if !args["cursor"].is_null() {
		let raw = args["cursor"]
			.as_str()
			.filter(|s| s.len() <= 80)
			.ok_or_else(bad)?;
		let text = String::from_utf8(URL_SAFE_NO_PAD.decode(raw).map_err(|_| bad())?)
			.map_err(|_| bad())?;
		let (day, id) = text.split_once('|').ok_or_else(bad)?;
		if day.len() != 10 || id.len() != 36 {
			return Err(bad());
		}
		let date = crate::api::budget::parse_timestamp(day)?;
		let key = parse_id::<Journal>(id, "journalId")?;
		query = query.filter(|j| j.date.lt(date) | (j.date.eq(date) & j.id.lt(key)));
	}
	let tx = state.db.begin_serializable().await?;
	let journals = query
		.order_by(|j| j.date.desc())
		.order_by(|j| j.id.desc())
		.limit(limit)
		.all(&tx)
		.await?;
	if journals.is_empty() {
		tx.commit().await?;
		return Ok(vec![]);
	}
	let accounts = chart(&tx, eid).await?;
	let bank: HashSet<_> = Account::query()
		.filter(|a| a.entity_id.eq(eid))
		.all(&tx)
		.await?
		.into_iter()
		.filter_map(|a| a.ledger_account_id)
		.collect();
	let ids: Vec<_> = journals.iter().map(|j| j.id).collect();
	let lines = JournalLine::query()
		.filter(|l| l.journal_id.in_list(ids.clone()))
		.order_by(|l| l.line_number.asc())
		.all(&tx)
		.await?;
	tx.commit().await?;
	let mut grouped = HashMap::<_, Vec<_>>::new();
	for line in lines {
		grouped.entry(line.journal_id).or_default().push(line);
	}
	let mut out = Vec::with_capacity(journals.len());
	for header in journals {
		let journal = journal_json(&header);
		let (mut debits, mut credits) = (Vec::new(), Vec::new());
		let mut total = 0i64;
		let mut receipt = false;
		for line in grouped.remove(&header.id).unwrap_or_default() {
			let account = within_book(&accounts, line.ledger_account_id)?;
			total = total
				.checked_add(line.base_debit_minor)
				.ok_or_else(|| ApiError::validation("Journal total overflow."))?;
			if line.debit_minor > 0
				&& (account.kind == "expense"
					|| (account.kind == "asset"
						&& account.system_role.is_none()
						&& !bank.contains(&account.id.uuid())))
			{
				receipt = true;
			}
			let names = if line.debit_minor > 0 {
				&mut debits
			} else {
				&mut credits
			};
			if !names.contains(&account.name) {
				names.push(account.name.clone());
			}
		}
		out.push(JournalPageWire {
			journal,
			base_total_minor: total,
			debit_account_names: debits,
			credit_account_names: credits,
			receipt_expected: receipt,
		});
	}
	Ok(out)
}
