//! Typed reporting for existing books. Never infer base amounts from today's prices.
use super::*;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use openbudget_db::{Entity, Tx};
use std::collections::HashSet;

fn boundary(args: &Value, name: &str) -> Result<Option<DateTime<Utc>>, ApiError> {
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

pub(super) async fn page(
	state: &BackendState,
	eid: Id<Entity>,
	args: &Value,
) -> Result<Vec<Value>, ApiError> {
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
		let mut value = journal_json(&header);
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
		value["baseTotalMinor"] = json!(total);
		value["debitAccountNames"] = json!(debits);
		value["creditAccountNames"] = json!(credits);
		value["receiptExpected"] = json!(receipt);
		out.push(value);
	}
	Ok(out)
}

pub(super) async fn trial(
	state: &BackendState,
	entity: &Entity,
	args: &Value,
) -> Result<Value, ApiError> {
	let eid = entity.id;
	let date = boundary(args, "asOf")?
		.ok_or_else(|| ApiError::validation("Missing trial balance date."))?;
	let tx = state.db.begin_serializable().await?;
	let accounts = chart(&tx, eid).await?;
	let journals = Journal::query()
		.filter(|j| j.entity_id.eq(eid) & j.date.lte(date))
		.all(&tx)
		.await?;
	// Both the original and its later compensating journal are real postings.
	let ids: Vec<_> = journals
		.into_iter()
		.filter(|j| matches!(j.status.as_str(), "posted" | "reversed"))
		.map(|j| j.id)
		.collect();
	let mut entries = Vec::new();
	let mut codes = HashMap::new();
	let mut totals = [0i64; 2];
	for chunk in ids.chunks(500) {
		let lines = JournalLine::query()
			.filter(|l| l.journal_id.in_list(chunk.to_vec()))
			.all(&tx)
			.await?;
		let mut by_journal = HashMap::new();
		for line in lines {
			let account = within_book(&accounts, line.ledger_account_id)?;
			codes.insert(account.code.clone(), account);
			let sides = [line.base_debit_minor, line.base_credit_minor];
			let sum = by_journal.entry(line.journal_id).or_insert([0i64; 2]);
			for (i, amount) in sides.into_iter().enumerate() {
				totals[i] = totals[i]
					.checked_add(amount)
					.filter(|_| amount >= 0)
					.ok_or_else(|| ApiError::validation("Invalid trial balance amount."))?;
				sum[i] += amount;
			}
			entries.push(TrialBalanceEntry {
				account_code: account.code.clone(),
				account_name: account.name.clone(),
				account_type: LedgerAccountType::parse(&account.kind)
					.ok_or_else(|| ApiError::validation("Invalid ledger account type."))?,
				functional_debit_minor: line.base_debit_minor,
				functional_credit_minor: line.base_credit_minor,
			});
		}
		if by_journal.len() != chunk.len() || by_journal.values().any(|[d, c]| d != c || *d == 0) {
			return Err(ApiError::validation("Incomplete or unbalanced journal."));
		}
	}
	tx.commit().await?;
	let report = compute_trial_balance(&entries);
	let mut rows = vec![];
	for row in report.rows {
		let account = codes[&row.account_code];
		let mut item = json!(row);
		item["ledgerAccountId"] = json!(account.id.to_string());
		item["systemRole"] = json!(account.system_role);
		rows.push(item);
	}
	Ok(
		json!({"entityId":eid.to_string(),"asOf":date.to_rfc3339(),"currencyCode":entity.base_currency_code,
    "rows":rows,"totalDebitMinor":report.total_debit_minor,"totalCreditMinor":report.total_credit_minor,"isBalanced":report.is_balanced}),
	)
}
