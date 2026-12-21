use super::*;
use openbudget_db::AuditEvent;
use openbudget_money::convert_minor_units;
use openbudget_money::currency_decimals_for_code;

pub async fn handle_ledger(
	state: &BackendState,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Outcome<Response> {
	let fmt = WireFormat::negotiate(headers);
	let user = state.authenticate(headers).await?;
	let args: Value = decode_body(headers, body)?;
	let value = Box::pin(dispatch(state, user, method, &args)).await?;
	Ok(encode_response(fmt, &value))
}

pub(super) async fn dispatch(
	state: &BackendState,
	user: User,
	m: &str,
	v: &Value,
) -> Outcome<Value> {
	let jid = optional::<Journal>(v, "journalId")?;
	let eid = match m {
		"archiveAccount" => {
			let key = id(v, "accountId")?;
			LedgerAccount::query()
				.filter(|r| r.id.eq(key))
				.first(&state.db)
				.await?
				.ok_or_else(|| Error::not_found("Ledger account not found."))?
				.entity_id
		}
		"postJournal"
		| "postReviewedJournal"
		| "deleteDraftJournal"
		| "reverseJournal"
		| "listJournalLines" => {
			let key = id(v, "journalId")?;
			Journal::query()
				.filter(|j| j.id.eq(key))
				.first(&state.db)
				.await?
				.ok_or_else(|| Error::not_found("Journal not found."))?
				.entity_id
		}
		_ => id(v, "entityId")?,
	};
	let read = matches!(
		m,
		"listJournals"
			| "listJournalLines"
			| "listAccounts"
			| "listAuditEvents"
			| "getLockDate"
			| "trialBalance"
			| "listBankTransactions"
	);
	let role = if read {
		RoleLevel::Viewer
	} else if m == "enableLedger" {
		RoleLevel::Owner
	} else {
		RoleLevel::Books
	};
	let (entity, _) = state.require_entity(user, eid, role).await?;
	if let Some(key) = jid {
		journal_in(&state.db, eid, key).await?;
	}
	if let Some(t) = optional(v, "sourceTransactionId")? {
		// Scope the legacy input even though manual drafts never copy it.
		// Only bankJournal can set the source, transaction and revision.
		transaction_in(&state.db, eid, t).await?;
	}
	if matches!(m, "listBankTransactions" | "bankJournal") {
		account_in(&state.db, eid, id(v, "accountId")?).await?;
		if m == "bankJournal" {
			transaction_in(&state.db, eid, id(v, "transactionId")?).await?;
		}
	}
	if read {
		ledger(&entity)?;
		return match m {
			"listAccounts" => {
				let mut rows = LedgerAccount::query()
					.filter(|r| r.entity_id.eq(eid))
					.order_by(|r| r.code.asc())
					.all(&state.db)
					.await?;
				if v["includeArchived"] != true {
					rows.retain(|r| r.archived_at.is_none())
				}
				Ok(json!(
					rows.iter().map(ledger_account_json).collect::<Vec<_>>()
				))
			}
			"listJournals" => {
				for k in ["fromDate", "toDate"] {
					if !v[k].is_null() {
						date(v, k)?;
					}
				}
				Ok(json!(history::page(state, eid, v).await?))
			}
			"listJournalLines" => {
				let key = id(v, "journalId")?;
				let rows = JournalLine::query()
					.filter(|l| l.journal_id.eq(key))
					.order_by(|l| l.line_number.asc())
					.order_by(|l| l.id.asc())
					.all(&state.db)
					.await?;
				history::check_lines(state, eid, rows.iter().map(|l| l.ledger_account_id)).await?;
				Ok(json!(
					rows.iter().map(journal_line_json).collect::<Vec<_>>()
				))
			}
			"getLockDate" => Ok(json!(
				LedgerPeriodLock::query()
					.filter(|l| l.entity_id.eq(eid))
					.first(&state.db)
					.await?
					.as_ref()
					.map(lock_view)
			)),
			"listAuditEvents" => {
				let limit = if v["limit"].is_null() {
					100
				} else {
					number(v, "limit")?
				};
				if !(1..=200).contains(&limit) {
					return Err(Error::validation("limit must be between 1 and 200"));
				}
				let mut q = AuditEvent::query().filter(|r| r.entity_id.eq(eid));
				if !v["before"].is_null() {
					let d = crate::api::budget::parse_timestamp(
						v["before"].as_str().unwrap_or_default(),
					)?;
					q = q.filter(|r| r.created_at.lt(d));
				}
				let rows = q
					.order_by(|r| r.created_at.desc())
					.order_by(|r| r.id.desc())
					.limit(limit as _)
					.all(&state.db)
					.await?;
				Ok(json!(rows.iter().map(|r|json!({"id":r.id.to_string(),"entityId":eid.to_string(),"actorId":r.actor_id.to_string(),"subjectId":r.subject_id,"subjectType":r.subject_type,"action":r.action,"payloadJson":r.payload_json,"createdAt":r.created_at})).collect::<Vec<_>>()))
			}
			"listBankTransactions" => Box::pin(bank::list(state, &entity, v)).await,
			_ => trial(state, entity, date(v, "asOf")?).await,
		};
	}
	let (tx, mut e) = write(
		state,
		user,
		eid,
		role,
		if m == "bankJournal" {
			Operation::Bank
		} else {
			Operation::Ledger
		},
	)
	.await?;
	if m != "enableLedger" {
		ledger(&e)?;
	}
	let answer = match m {
		"enableLedger" => chart::enable(&tx, &mut e, user).await?,
		"archiveAccount" | "createAccount" => chart::mutate(&tx, &e, user, m, v).await?,
		"setLockDate" => set_lock(&tx, &e, user, date(v, "lockDate")?).await?,
		"bankJournal" => Box::pin(bank::resolve(&tx, &e, user, v)).await?,
		"saveDraftJournal"
		| "deleteDraftJournal"
		| "postJournal"
		| "postReviewedJournal"
		| "reverseJournal" => Box::pin(change(&tx, &e, user, m, v, jid)).await?,
		_ => return Err(Error::not_found("Unknown ledger method.")),
	};
	tx.commit().await?;
	if m == "enableLedger" {
		state.invalidate_entity(eid)
	}
	Ok(answer)
}

fn lock_view(l: &LedgerPeriodLock) -> Value {
	json!({"id":l.id.to_string(),"entityId":l.entity_id.to_string(),"lockDate":l.lock_date.to_rfc3339(),"setBy":l.set_by.to_string(),"setAt":l.set_at})
}
pub(super) async fn set_lock(tx: &Tx, e: &Entity, user: User, d: Day) -> Outcome<Value> {
	let row = LedgerPeriodLock::query()
		.filter(|r| r.entity_id.eq(e.id))
		.first(tx)
		.await?;
	let before = row.as_ref().map(|l| l.lock_date);
	let l = if let Some(mut l) = row {
		lock(tx, "ledger_period_lock", l.id.uuid()).await?;
		l.lock_date = d;
		l.set_at = stamp();
		l.set_by = user;
		l.save(tx).await?;
		l
	} else {
		NewLedgerPeriodLock {
			entity_id: e.id,
			lock_date: d,
			set_by: user,
		}
		.insert(tx)
		.await?
	};
	audit(tx,e,user,"lockSet","periodLock",l.id.uuid(),json!({"before":{"lockDate":before},"after":{"lockDate":d},"setBy":user.to_string(),"setAt":l.set_at})).await?;
	Ok(lock_view(&l))
}
pub(super) async fn open(tx: &Tx, e: &Entity, d: Day) -> Outcome<()> {
	if let Some(l) = LedgerPeriodLock::query()
		.filter(|r| r.entity_id.eq(e.id))
		.first(tx)
		.await?
		&& d <= l.lock_date
	{
		return Err(Error::validation(format!(
			"The period on or before {} is locked; use an open date.",
			l.lock_date.date_naive()
		)));
	}
	Ok(())
}

fn rate(raw: &str) -> String {
	let s = raw.trim();
	let (whole, frac) = s.split_once('.').unwrap_or((s, ""));
	if !s.ends_with('.')
		&& whole.trim_start_matches('0') == "1"
		&& frac.trim_matches('0').is_empty()
	{
		"1".into()
	} else {
		s.into()
	}
}

fn inputs(v: &Value, j: &Journal) -> Outcome<Vec<JournalLine>> {
	v["lines"]
		.as_array()
		.ok_or_else(|| Error::validation("Missing journal lines."))?
		.iter()
		.enumerate()
		.map(|(i, l)| {
			let amount = |k: &str| {
				if l.get(k).is_none() {
					Ok(0)
				} else {
					number(l, k)
				}
			};
			Ok(NewJournalLine {
				journal_id: j.id,
				ledger_account_id: id(l, "ledgerAccountId")?,
				line_number: i as i32,
				description: text(l, "description"),
				tax_code: text(l, "taxCode"),
				debit_minor: amount("debitMinor")?,
				credit_minor: amount("creditMinor")?,
				base_debit_minor: amount("baseDebitMinor")?,
				base_credit_minor: amount("baseCreditMinor")?,
				currency_code: currency(l["currencyCode"].as_str().unwrap_or_default())?,
				fx_rate: rate(l.get("fxRate").map_or("1", |x| x.as_str().unwrap_or(""))),
				fx_rate_source: s_opt(l, "fxRateSource").unwrap_or("identity").into(),
				fx_rate_date: if l["fxRateDate"].is_null() {
					j.date
				} else {
					date(l, "fxRateDate")?
				},
			}
			.into_row())
		})
		.collect()
}

pub(super) async fn validate(
	tx: &Tx,
	e: &Entity,
	j: &Journal,
	rows: &[JournalLine],
) -> Outcome<i64> {
	let accounts = LedgerAccount::query()
		.filter(|a| a.entity_id.eq(e.id))
		.all(tx)
		.await?;
	let mut drafts = vec![];
	let mut total = 0i64;
	for (index, l) in rows.iter().enumerate() {
		let a = accounts
			.iter()
			.find(|a| a.id == l.ledger_account_id)
			.ok_or_else(|| {
				Error::validation(format!(
					"Line {} references an account outside this entity.",
					index + 1
				))
			})?;
		let label = format!("Line {} ({})", index + 1, a.code);
		for (field, n) in [
			("debitMinor", l.debit_minor),
			("creditMinor", l.credit_minor),
			("baseDebitMinor", l.base_debit_minor),
			("baseCreditMinor", l.base_credit_minor),
		] {
			if n < 0 {
				return Err(Error::validation(format!(
					"{label} {field} must not be negative."
				)));
			}
			if n > openbudget_money::MAX_SAFE_MINOR {
				return Err(Error::validation(format!(
					"{label} {field} exceeds the safe minor-unit range."
				)));
			}
		}
		if j.source != "reversal" {
			if a.archived_at.is_some() {
				return Err(Error::validation(format!(
					"Account {} is archived and takes no new lines.",
					a.code
				)));
			}
			if let Some(
				role @ ("accountsReceivable"
				| "accountsPayable"
				| "vatControl"
				| "payrollLiabilities"
				| "accounts_receivable"
				| "accounts_payable"
				| "vat_control"
				| "payroll_liability"),
			) = a.system_role.as_deref()
			{
				return Err(Error::validation(format!(
					"Manual journals cannot post to control account {} ({role}). Post through an invoice or bill once documents exist.",
					a.code
				)));
			}
		}
		let c = currency(&l.currency_code)?;
		if convert_minor_units(0, &l.fx_rate, 0, 0).is_none() {
			return Err(Error::validation(format!(
				"{label} has exchange rate \"{}\", which is not a positive decimal string.",
				l.fx_rate
			)));
		}
		if j.source != "reversal" && l.fx_rate_date > j.date {
			return Err(Error::validation(format!(
				"{label} has a rate date after the journal date."
			)));
		}
		if l.fx_rate_date.time() != chrono::NaiveTime::MIN {
			return Err(Error::validation(format!(
				"{label} fxRateDate must be a UTC calendar date."
			)));
		}
		if l.fx_rate_source == "identity" {
			if c != e.base_currency_code || rate(&l.fx_rate) != "1" {
				return Err(Error::validation(format!(
					"{label} uses the identity rate for {c}; identity is only valid for {} at rate 1.",
					e.base_currency_code
				)));
			}
		} else if c == e.base_currency_code {
			return Err(Error::validation(format!(
				"{label} is in the base currency and must use the identity rate."
			)));
		} else if !matches!(l.fx_rate_source.as_str(), "market" | "manual" | "implied") {
			return Err(Error::validation(format!(
				"{label} has an invalid exchange rate source."
			)));
		}
		for (n, base) in [
			(l.debit_minor, l.base_debit_minor),
			(l.credit_minor, l.base_credit_minor),
		] {
			let expected = convert_minor_units(
				n,
				&l.fx_rate,
				currency_decimals_for_code(&c),
				currency_decimals_for_code(&e.base_currency_code),
			)
			.ok_or_else(|| {
				Error::validation(format!(
					"{label} conversion exceeds the safe minor-unit range."
				))
			})?;
			if expected != base {
				return Err(Error::validation(format!(
					"functionalMismatch: {label} converts {n} {c} at {} to {expected} minor, not {base} minor.",
					l.fx_rate
				)));
			}
		}
		total = total
			.checked_add(l.base_debit_minor)
			.ok_or_else(|| Error::validation("Journal total overflow."))?;
		drafts.push(JournalLineDraft {
			ledger_account_id: a.id.to_string(),
			currency_code: c,
			debit_minor: l.debit_minor,
			credit_minor: l.credit_minor,
			base_debit_minor: l.base_debit_minor,
			base_credit_minor: l.base_credit_minor,
		});
	}
	validate_journal_lines(&drafts, &e.base_currency_code).map_err(Error::validation)?;
	Ok(total)
}

fn matches_review(j: &Journal, rows: &[JournalLine], v: &Value) -> bool {
	let Ok(expected) = inputs(v, j) else {
		return false;
	};
	date(v, "date").ok() == Some(j.date)
		&& s_opt(v, "reference").unwrap_or_default() == j.reference
		&& text(v, "narration") == j.narration
		&& v["source"] == j.source
		&& rows.len() == expected.len()
		&& rows.iter().zip(expected).all(|(a, b)| {
			a.ledger_account_id == b.ledger_account_id
				&& a.description == b.description
				&& a.tax_code == b.tax_code
				&& a.debit_minor == b.debit_minor
				&& a.credit_minor == b.credit_minor
				&& a.base_debit_minor == b.base_debit_minor
				&& a.base_credit_minor == b.base_credit_minor
				&& a.currency_code == b.currency_code
				&& a.fx_rate == b.fx_rate
				&& a.fx_rate_source == b.fx_rate_source
				&& a.fx_rate_date == b.fx_rate_date
		})
}
pub(super) async fn change(
	tx: &Tx,
	e: &Entity,
	user: User,
	m: &str,
	v: &Value,
	jid: Option<Id<Journal>>,
) -> Outcome<Value> {
	let mut j = if let Some(key) = jid {
		lock(tx, "journal", key.uuid()).await?;
		Journal::query()
			.filter(|r| r.id.eq(key) & r.entity_id.eq(e.id))
			.first(tx)
			.await?
			.ok_or_else(|| Error::not_found("Journal not found."))?
	} else {
		NewJournal {
			entity_id: e.id,
			date: date(v, "date")?,
			reference: String::new(),
			narration: None,
			status: "draft".into(),
			source: "manual".into(),
			source_transaction_id: None,
			source_revision: None,
			posted_at: None,
			posted_by: None,
			reversal_of_journal_id: None,
		}
		.into_row()
	};
	let mut rows = JournalLine::query()
		.filter(|l| l.journal_id.eq(j.id))
		.order_by(|l| l.line_number.asc())
		.order_by(|l| l.id.asc())
		.all(tx)
		.await?;
	if m == "postReviewedJournal"
		&& (j.status != "draft" || !matches_review(&j, &rows, &v["confirmation"]))
	{
		return Err(Error::journal_draft_changed());
	}
	if m == "reverseJournal" {
		if j.status != "posted" {
			return Err(Error::validation(format!(
				"Only posted journals can be reversed; journal {} is {}.",
				j.reference, j.status
			)));
		}
		if let Some(existing) = Journal::query()
			.filter(|r| r.entity_id.eq(e.id) & r.reversal_of_journal_id.eq(Some(j.id)))
			.first(tx)
			.await?
		{
			return Err(Error::validation(format!(
				"Journal {} is already reversed by {}.",
				j.reference, existing.reference
			)));
		}
		let d = date(v, "date")?;
		open(tx, e, d).await?;
		let rev = NewJournal {
			entity_id: e.id,
			date: d,
			reference: if j.reference.is_empty() {
				format!("REV-{}", j.id)
			} else {
				format!("{}-REV", j.reference)
			},
			narration: Some(format!(
				"Reversal of {}",
				if j.reference.is_empty() {
					j.id.to_string()
				} else {
					j.reference.clone()
				}
			)),
			status: "posted".into(),
			source: "reversal".into(),
			source_transaction_id: None,
			source_revision: None,
			posted_at: Some(stamp()),
			posted_by: Some(user),
			reversal_of_journal_id: Some(j.id),
		}
		.insert(tx)
		.await?;
		validate(tx, e, &rev, &rows).await?;
		for l in &rows {
			NewJournalLine {
				journal_id: rev.id,
				line_number: l.line_number,
				ledger_account_id: l.ledger_account_id,
				description: l.description.clone(),
				debit_minor: l.credit_minor,
				credit_minor: l.debit_minor,
				base_debit_minor: l.base_credit_minor,
				base_credit_minor: l.base_debit_minor,
				currency_code: l.currency_code.clone(),
				fx_rate: l.fx_rate.clone(),
				fx_rate_date: l.fx_rate_date,
				fx_rate_source: l.fx_rate_source.clone(),
				tax_code: l.tax_code.clone(),
			}
			.insert(tx)
			.await?;
		}
		j.status = "reversed".into();
		j.save(tx).await?;
		audit(tx,e,user,"journalReversed","journal",rev.id.uuid(),json!({"before":{"originalJournalId":j.id.to_string(),"originalStatus":"posted","originalReference":j.reference,"originalDate":j.date,"originalPostedAt":j.posted_at,"originalPostedBy":j.posted_by.map(|u|u.to_string()),"lineCount":rows.len()},"after":{"reversalJournalId":rev.id.to_string(),"reversalDate":d,"originalStatus":"reversed"}})).await?;
		return Ok(json!(journal_json(&rev)));
	}
	if j.status != "draft" {
		let (reference, status) = (&j.reference, &j.status);
		return Err(Error::validation(match m {
			"deleteDraftJournal" => format!(
				"Journal {reference} is {status} and cannot be deleted; post a reversal instead."
			),
			"saveDraftJournal" => {
				format!("Journal {reference} is {status} and immutable; post a reversal instead.")
			}
			_ => format!("Only draft journals can be posted; journal {reference} is {status}."),
		}));
	}
	if j.source_transaction_id.is_some() || j.reversal_of_journal_id.is_some() {
		return Err(Error::validation("Only manual drafts can be changed."));
	}
	open(tx, e, j.date).await?;
	if m == "deleteDraftJournal" {
		JournalLine::query()
			.filter(|l| l.journal_id.eq(j.id))
			.delete(tx)
			.await?;
		audit(
			tx,
			e,
			user,
			"journalDraftDeleted",
			"journal",
			j.id.uuid(),
			json!({"before":{"reference":j.reference,"date":j.date,"lineCount":rows.len()},"after":null}),
		)
		.await?;
		j.destroy(tx).await?;
		return Ok(Value::Null);
	}
	if m == "saveDraftJournal" {
		j.date = date(v, "date")?;
		open(tx, e, j.date).await?;
		j.reference = text(v, "reference").unwrap_or_default();
		j.narration = text(v, "narration");
		j.source = s_opt(v, "source").unwrap_or("manual").into();
		rows = inputs(v, &j)?;
	}
	if !matches!(j.source.as_str(), "manual" | "opening" | "imported") {
		return Err(Error::validation("This journal source is reserved."));
	}
	let total = validate(tx, e, &j, &rows).await?;
	if m == "saveDraftJournal" {
		if jid.is_some() {
			j.save(tx).await?;
			JournalLine::query()
				.filter(|l| l.journal_id.eq(j.id))
				.delete(tx)
				.await?;
		} else {
			insert_many_fast(tx, vec![j.clone()]).await?;
		}
		insert_many_fast(tx, rows).await?;
	} else {
		j.status = "posted".into();
		j.posted_at = Some(stamp());
		j.posted_by = Some(user);
		j.save(tx).await?;
		audit(tx,e,user,"journalPosted","journal",j.id.uuid(),json!({"before":{"status":"draft","postedAt":null,"postedBy":null,"reference":j.reference,"date":j.date,"lineCount":rows.len()},"after":{"status":"posted","postedAt":j.posted_at,"postedBy":user.to_string(),"totalBaseDebitMinor":total}})).await?;
	}
	Ok(json!(journal_json(&j)))
}
async fn trial(state: &BackendState, entity: Entity, as_of: Day) -> Outcome<Value> {
	let eid = entity.id;
	// Both chart metadata and posted amounts must describe the same instant.
	let tx = state.db.begin_serializable().await?;
	let accounts = LedgerAccount::query()
		.filter(|a| a.entity_id.eq(eid))
		.all(&tx)
		.await?;
	let totals = crate::api::sql_agg::trial_balance_totals(&tx, eid, Some(as_of)).await?;
	tx.commit().await?;
	let acc_map: HashMap<Id<LedgerAccount>, &LedgerAccount> =
		accounts.iter().map(|a| (a.id, a)).collect();
	let mut entries = Vec::with_capacity(totals.len());
	let mut by_code = HashMap::new();
	let mut sum = [0i64; 2];
	for (acc_id, debit_minor, credit_minor) in totals {
		let acc = acc_map
			.get(&acc_id)
			.ok_or_else(|| ApiError::validation("Journal references another ledger."))?;
		for (side, value) in sum.iter_mut().zip([debit_minor, credit_minor]) {
			*side = side
				.checked_add(value)
				.filter(|_| value >= 0)
				.ok_or_else(|| ApiError::validation("Invalid trial balance total."))?;
		}
		by_code.insert(&acc.code, acc);
		entries.push(TrialBalanceEntry {
			account_code: acc.code.clone(),
			account_name: acc.name.clone(),
			account_type: LedgerAccountType::parse(&acc.kind)
				.ok_or_else(|| ApiError::validation("Invalid ledger account type."))?,
			functional_debit_minor: debit_minor,
			functional_credit_minor: credit_minor,
		});
	}
	let tb = compute_trial_balance(&entries);
	let rows = tb
		.rows
		.into_iter()
		.map(|row| {
			let account = by_code[&row.account_code];
			TrialBalanceRowWire {
				ledger_account_id: account.id.to_string(),
				system_role: account.system_role.clone(),
				row,
			}
		})
		.collect();
	if !tb.is_balanced {
		return Err(Error::validation("Trial balance does not balance."));
	}
	Ok(json!(TrialBalanceWire {
		entity_id: eid.to_string(),
		as_of: as_of.to_rfc3339(),
		currency_code: entity.base_currency_code,
		rows,
		total_debit_minor: tb.total_debit_minor,
		total_credit_minor: tb.total_credit_minor,
		is_balanced: true
	}))
}
