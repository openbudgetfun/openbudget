use super::*;
use crate::api::budget::transaction_line_json;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use openbudget_db::HISTORY;
use openbudget_db::Payee;
use openbudget_db::TransactionLine;
use openbudget_db::Transfer;
use std::collections::HashSet;

fn check(a: &Account) -> Outcome<()> {
	if a.balance_source != "transactions"
		|| !matches!(a.kind.as_str(), "checking" | "savings" | "creditCard")
	{
		return Err(Error::validation(
			"Choose a checking, savings or credit card register.",
		));
	}
	Ok(())
}

pub(super) async fn list(state: &BackendState, e: &Entity, v: &Value) -> Outcome<Value> {
	let account = account_in(&state.db, e.id, id(v, "accountId")?).await?;
	check(&account)?;
	let tx = state.db.begin_serializable().await?;
	let mut q = Transaction::query().filter(|t| {
		// The books start at the opening balance, so its history is not
		// waiting to be booked.
		t.entity_id.eq(e.id)
			& t.account_id.eq(account.id)
			& t.external_id.is_not_null()
			& t.kind.ne(HISTORY.to_owned())
	});
	if !v["cursor"].is_null() {
		let bad = || Error::validation("Invalid transaction cursor");
		let raw = v["cursor"]
			.as_str()
			.filter(|s| s.len() <= 100)
			.ok_or_else(bad)?;
		let s = String::from_utf8(URL_SAFE_NO_PAD.decode(raw).map_err(|_| bad())?)
			.map_err(|_| bad())?;
		let (day, key) = s
			.split_once('|')
			.filter(|(d, k)| d.len() == 10 && k.len() == 36)
			.ok_or_else(bad)?;
		let d = date(&json!({"date":day}), "date")?;
		let key = parse_id(key, "transactionId")?;
		q = q.filter(|t| t.date.lt(d) | (t.date.eq(d) & t.id.lt(key)));
	}
	let mut rows = q
		.order_by(|t| t.date.desc())
		.order_by(|t| t.id.desc())
		.limit(51)
		.all(&tx)
		.await?;
	let next = (rows.len() > 50)
		.then(|| URL_SAFE_NO_PAD.encode(format!("{}|{}", rows[49].date.date_naive(), rows[49].id)));
	rows.truncate(50);
	let mut items = views(&tx, e, &rows).await?;
	if !rows.is_empty() {
		let ids = rows.iter().map(|t| t.id).collect::<Vec<_>>();
		let mut booked = HashMap::new();
		for j in Journal::query()
			.filter(|j| j.entity_id.eq(e.id) & j.source_transaction_id.in_list(ids))
			.all(&tx)
			.await?
		{
			if let Some(key) = j.source_transaction_id
				&& j.status != "reversed"
			{
				booked.insert(key, j.id);
			}
		}
		let mut moved = HashMap::<_, i128>::new();
		let mut candidates = vec![];
		if let Some(bank) = account.ledger_account_id {
			let first = rows.last().unwrap().date - Duration::days(7);
			let last = rows[0].date + Duration::days(7);
			candidates = Journal::query()
				.filter(|j| {
					j.entity_id.eq(e.id)
						& j.date.gte(first)
						& j.date.lte(last) & j.source_transaction_id.is_null()
						& j.reversal_of_journal_id.is_null()
						& j.status.eq("posted".to_owned())
				})
				.order_by(|j| j.id.asc())
				.all(&tx)
				.await?;
			for batch in candidates.chunks(500) {
				let keys = batch.iter().map(|j| j.id).collect::<Vec<_>>();
				for l in JournalLine::query()
					.filter(|l| {
						l.journal_id.in_list(keys) & l.ledger_account_id.eq(Id::from_uuid(bank))
					})
					.all(&tx)
					.await?
				{
					*moved.entry(l.journal_id).or_default() +=
						i128::from(l.base_debit_minor) - i128::from(l.base_credit_minor);
				}
			}
		}
		let mut used = HashSet::new();
		for (item, t) in items.iter_mut().zip(rows) {
			if let Some(key) = booked.get(&t.id) {
				item["bookedJournalId"] = json!(key);
				continue;
			}
			if t.amount_minor != 0
				&& let Some(j) = candidates
					.iter()
					.filter(|j| {
						!used.contains(&j.id)
							&& moved.get(&j.id) == Some(&i128::from(t.base_amount_minor))
							&& (j.date - t.date).num_days().abs() <= 7
					})
					.min_by_key(|j| (j.date - t.date).num_days().abs())
			{
				used.insert(j.id);
				item["suggestedJournalId"] = json!(j.id);
				item["suggestedJournalReference"] = json!(j.reference);
			}
		}
	}
	tx.commit().await?;
	Ok(json!({"items":items,"nextCursor":next}))
}

pub(super) async fn resolve(tx: &Tx, e: &Entity, user: User, v: &Value) -> Outcome<Value> {
	let aid = id::<Account>(v, "accountId")?;
	let tid = id::<Transaction>(v, "transactionId")?;
	let revision = number(v, "revision")?;
	lock(tx, "account", aid.uuid()).await?;
	let a = Account::query()
		.filter(|a| a.entity_id.eq(e.id) & a.id.eq(aid))
		.first(tx)
		.await?
		.ok_or_else(|| Error::not_found("Bank account not found."))?;
	check(&a)?;
	lock(tx, "transaction", tid.uuid()).await?;
	let t = Transaction::query()
		.filter(|t| t.entity_id.eq(e.id) & t.account_id.eq(aid) & t.id.eq(tid))
		.first(tx)
		.await?
		.ok_or_else(|| Error::not_found("Bank transaction not found."))?;
	if t.revision != revision {
		return Err(Error::validation(
			"This bank transaction changed. Select it again.",
		));
	}
	let posted = Journal::query()
		.filter(|j| j.entity_id.eq(e.id) & j.source_transaction_id.eq(Some(tid)))
		.all(tx)
		.await?;
	if let Some(j) = posted
		.iter()
		.find(|j| j.source == "transaction" && j.source_revision == Some(revision))
	{
		return Ok(json!(journal_json(j)));
	}
	if posted.iter().any(|j| j.status != "reversed") {
		return Err(Error::validation(
			"An earlier revision already has a book entry.",
		));
	}
	writable(e, Operation::Bank)?;
	let Some(bank) = a.ledger_account_id else {
		return Err(Error::validation("Link this register to the books first."));
	};
	if t.external_id.is_none()
		|| t.kind != "standard"
		|| t.amount_minor == 0
		|| t.date.time() != chrono::NaiveTime::MIN
	{
		return Err(Error::validation(
			"Only imported bank movements can be recorded here.",
		));
	}
	if a.currency_code != e.base_currency_code
		|| t.amount_minor != t.base_amount_minor
		|| t.fx_rate_source != "identity"
	{
		return Err(Error::validation(
			"This bank transaction needs foreign currency accounting.",
		));
	}
	if Transfer::query()
		.filter(|x| x.from_transaction_id.eq(tid) | x.to_transaction_id.eq(tid))
		.first(tx)
		.await?
		.is_some()
	{
		return Err(Error::validation(
			"A bank transfer needs both sides recorded together.",
		));
	}
	journal::open(tx, e, t.date).await?;
	let lines = TransactionLine::query()
		.filter(|l| l.transaction_id.eq(tid))
		.limit(2)
		.all(tx)
		.await?;
	if lines.len() != 1
		|| lines[0].amount_minor != t.amount_minor
		|| lines[0].base_amount_minor != t.base_amount_minor
		|| lines[0].sales_tax_minor.is_some()
		|| lines[0].business_use_percent.is_some()
		|| lines[0].tax_category_code.is_some()
	{
		return Err(Error::validation(
			"Bank transactions with splits or existing tax coding need separate review.",
		));
	}
	let category = if let Some(key) = optional(v, "categoryId")? {
		Some(
			LedgerAccount::query()
				.filter(|r| r.entity_id.eq(e.id) & r.id.eq(key))
				.first(tx)
				.await?
				.ok_or_else(|| {
					Error::validation("Choose an income or expense category for this transaction.")
				})?,
		)
	} else {
		None
	};
	let Some(c) = category else {
		return Ok(Value::Null);
	};
	if c.system_role.is_some()
		|| c.currency_code
			.as_ref()
			.is_some_and(|s| s != &a.currency_code)
		|| !matches!(c.kind.as_str(), "expense" | "income")
		|| lines[0]
			.ledger_account_id
			.is_some_and(|key| key != c.id.uuid())
	{
		return Err(Error::validation(
			"Choose an income or expense category for this transaction.",
		));
	}
	let narration = if !t.description.trim().is_empty() {
		Some(t.description.trim().to_owned())
	} else if let Some(pid) = t.payee_id {
		Payee::query()
			.filter(|p| p.entity_id.eq(e.id) & p.id.eq(pid))
			.first(tx)
			.await?
			.map(|p| p.name)
	} else {
		None
	};
	let j = NewJournal {
		entity_id: e.id,
		date: t.date,
		reference: String::new(),
		narration,
		status: "posted".into(),
		source: "transaction".into(),
		source_transaction_id: Some(tid),
		source_revision: Some(revision),
		posted_at: Some(stamp()),
		posted_by: Some(user),
		reversal_of_journal_id: None,
	}
	.insert(tx)
	.await
	.map_err(taken(
		"This bank movement is already in the books. Select it again.",
	))?;
	let n = t
		.amount_minor
		.checked_abs()
		.ok_or_else(|| Error::validation("Invalid amount."))?;
	let rows = [Id::from_uuid(bank), c.id]
		.into_iter()
		.enumerate()
		.map(|(i, key)| {
			let (dr, cr) = if (i == 0) == (t.amount_minor > 0) {
				(n, 0)
			} else {
				(0, n)
			};
			NewJournalLine {
				journal_id: j.id,
				ledger_account_id: key,
				line_number: i as i32,
				description: None,
				tax_code: None,
				debit_minor: dr,
				credit_minor: cr,
				base_debit_minor: dr,
				base_credit_minor: cr,
				currency_code: a.currency_code.clone(),
				fx_rate: t.fx_rate.clone(),
				fx_rate_date: t.fx_rate_date,
				fx_rate_source: t.fx_rate_source.clone(),
			}
			.into_row()
		})
		.collect::<Vec<_>>();
	journal::validate(tx, e, &j, &rows).await?;
	insert_many_fast(tx, rows).await?;
	audit(tx,e,user,"journalPosted","journal",j.id.uuid(),json!({"status":"posted","sourceTransactionId":tid,"sourceRevision":revision,"totalBaseDebitMinor":n})).await?;
	Ok(json!(journal_json(&j)))
}
async fn views(tx: &Tx, e: &Entity, rows: &[Transaction]) -> Outcome<Vec<Value>> {
	if rows.is_empty() {
		return Ok(vec![]);
	}
	let ids = rows.iter().map(|t| t.id).collect::<Vec<_>>();
	let mut lines = HashMap::<_, Vec<_>>::new();
	for l in TransactionLine::query()
		.filter(|l| l.transaction_id.in_list(ids.clone()))
		.order_by(|l| l.sort_order.asc())
		.order_by(|l| l.id.asc())
		.all(tx)
		.await?
	{
		lines
			.entry(l.transaction_id)
			.or_default()
			.push(transaction_line_json(&l));
	}
	let books = vec![e.id];
	let mut peer_ids = HashMap::new();
	for p in Transfer::query()
		.filter(|p| {
			p.from_transaction_id.in_list(ids.clone()) | p.to_transaction_id.in_list(ids.clone())
		})
		.all(tx)
		.await?
	{
		let (a, b) = (p.from_transaction_id, p.to_transaction_id);
		for (k, other) in [(a, b), (b, a)] {
			if ids.contains(&k) && (a == b || peer_ids.insert(k, (other, p.id)).is_some()) {
				return Err(Error::validation("Ambiguous transfer link."));
			}
		}
	}
	let mut peers = HashMap::new();
	if !peer_ids.is_empty() {
		let keys = peer_ids.values().map(|p| p.0).collect::<Vec<_>>();
		for t in Transaction::query()
			.filter(|t| t.entity_id.in_list(books.clone()) & t.id.in_list(keys))
			.all(tx)
			.await?
		{
			peers.insert(t.id, t);
		}
	}
	let account_ids = rows
		.iter()
		.chain(peers.values())
		.map(|t| t.account_id)
		.collect::<Vec<_>>();
	let accounts = Account::query()
		.filter(|a| a.entity_id.in_list(books.clone()) & a.id.in_list(account_ids))
		.all(tx)
		.await?
		.into_iter()
		.map(|a| (a.id, a))
		.collect::<HashMap<_, _>>();
	let pids = rows.iter().filter_map(|t| t.payee_id).collect::<Vec<_>>();
	let mut payees = HashMap::new();
	if !pids.is_empty() {
		for p in Payee::query()
			.filter(|p| p.entity_id.in_list(books) & p.id.in_list(pids))
			.all(tx)
			.await?
		{
			payees.insert((p.entity_id, p.id), p.name);
		}
	}
	rows.iter()
		.map(|t| {
			let a = accounts
				.get(&t.account_id)
				.filter(|a| a.entity_id == t.entity_id)
				.ok_or_else(|| Error::not_found("Account not found."))?;
			let peer = peer_ids.get(&t.id).and_then(|(other, k)| {
				let p = peers.get(other)?;
				let acc = accounts
					.get(&p.account_id)
					.filter(|a| a.entity_id == p.entity_id)?;
				Some(json!({
				"transferId": k,
				"transactionId": p.id,
				"accountId": acc.id,
				"accountName": acc.name,
				"entityId": p.entity_id,
				"amountMinor": p.amount_minor,
				"currencyCode": acc.currency_code
				}))
			});
			let mut header = json!(crate::api::budget::transaction_json(t));
			header["externalId"] = json!(t.external_id);
			header["recurringTransactionId"] = json!(t.recurring_transaction_id);
			let name = t.payee_id.and_then(|p| payees.get(&(t.entity_id, p)));
			Ok(json!({
			"transaction": header,
			"lines": lines.remove(&t.id).unwrap_or_default(),
			"accountCurrencyCode": a.currency_code,
			"accountName": a.name,
			"payeeName": name,
			"transferPeer": peer
			}))
		})
		.collect()
}
