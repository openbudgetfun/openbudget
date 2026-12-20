use super::fx::Price;
use super::writer::new_header;
use super::writer::posting;
use super::writer::simple_line;
use super::*;
use sha2::Digest;
use sha2::Sha256;

fn external(v: &Value, counts: &mut HashMap<String, usize>) -> Result<String> {
	let raw = v["date"].as_str().unwrap_or_default();
	let key = format!(
		"{}|{}|{}",
		raw.get(..10).unwrap_or(raw),
		number(v, "amountMinor")?,
		v["description"].as_str().unwrap_or_default()
	);
	let count = counts.entry(key.clone()).or_default();
	let ordinal = *count;
	*count += 1;
	if v["externalId"].is_null() {
		return Ok(format!(
			"csv:{:x}",
			Sha256::digest(format!("{key}|{ordinal}"))
		));
	}
	let s = v["externalId"].as_str().unwrap_or_default().trim();
	if s.is_empty() {
		return Err(invalid("externalId must not be blank"));
	}
	if s.encode_utf16().count() > 255 {
		return Err(invalid("externalId must be at most 255 characters"));
	}
	if s.bytes().any(|b| b.is_ascii_control()) {
		return Err(invalid("externalId must not contain control characters"));
	}
	Ok(s.into())
}
impl Register {
	pub(super) async fn reconcile(&mut self, v: &Value) -> Result<Value> {
		let mut a = self.bank(id(v, "accountId")?).await?;
		let e = self.book(a.entity_id)?;
		if posting(&a).is_err() {
			return Err(invalid("Reconciliation requires a transactions account"));
		}
		let date = day(v, "statementDate")?;
		writable_date(e, date, true)?;
		let target = safe(
			number(v, "statementBalanceMinor")?.into(),
			"statementBalanceMinor",
		)?;
		let rows = Transaction::query()
			.filter(|t| {
				t.entity_id.eq(e.id)
					& t.account_id.eq(a.id)
					& t.date.lte(date)
					& t.status
						.in_list(vec!["cleared".to_owned(), "reconciled".to_owned()])
			})
			.all(&self.tx)
			.await?;
		let cleared = safe(
			rows.iter().map(|t| i128::from(t.amount_minor)).sum(),
			"The cleared balance",
		)?;
		let diff = safe(
			i128::from(target) - i128::from(cleared),
			"The reconciliation difference",
		)?;
		let mut count = 0;
		let mut adjustment = None;
		if diff == 0 || v["createAdjustment"] == true {
			if e.archived_at.is_some() {
				return Err(invalid("An archived entity rejects reconciliation"));
			}
			if diff != 0 {
				if a.closed_at.is_some() {
					return Err(invalid("A closed account rejects new transactions"));
				}
				self.open_period(e, date).await?;
				let price = Price::resolve(&self.tx, &a, e, diff, date, None).await?;
				let mut input = new_header(&a, date, diff, price, &Value::Null)?;
				input.kind = "balanceAdjustment".into();
				input.description = "Reconciliation adjustment".into();
				input.status = "reconciled".into();
				let t = input.insert(&self.tx).await?;
				simple_line(&t, None).insert(&self.tx).await?;
				self.delta(a.id, diff);
				adjustment = Some(t.id.to_string());
				count += 1;
			}
			let mut months = HashSet::new();
			for mut t in rows.into_iter().filter(|t| t.status == "cleared") {
				t.status = "reconciled".into();
				t.save(&self.tx).await?;
				count += 1;
				months.insert(month_key_of(t.date.date_naive()));
			}
			if a.reconciled_through_date != Some(date) || count > 0 {
				if a.reconciled_through_date != Some(date) {
					a.reconciled_through_date = Some(date);
					a.save(&self.tx).await?;
				}
				months.insert(month_key_of(date.date_naive()));
				self.changes.extend(
					months
						.into_iter()
						.map(|m| Change(a.entity_id, Some(a.id), Some(m))),
				);
			}
		}
		Ok(
			json!({"clearedBalanceMinor":cleared,"differenceMinor":diff,"adjustmentTransactionId":adjustment,"reconciledCount":count}),
		)
	}

	// This stage is read-only. A rejected row never reserves its identifier
	// or creates a payee. Any persistence error aborts the entire import.
	async fn candidate(
		&self,
		a: &Account,
		v: &Value,
	) -> Result<(NewTransaction, Option<Id<Envelope>>)> {
		let e = self.book(a.entity_id)?;
		let n = safe(number(v, "amountMinor")?.into(), "amountMinor")?;
		if n == 0 {
			return Err(invalid("amountMinor must not be zero"));
		}
		let date = day(v, "date")?;
		writable_date(e, date, false)?;
		self.open_period(e, date).await?;
		let price = Price::resolve(&self.tx, a, e, n, date, None).await?;
		let mut input = new_header(a, date, n, price, &Value::Null)?;
		input.description = string(v, "description").unwrap_or_default();
		input.memo = string(v, "memo");
		let mut env = None;
		if let Some(name) = v["payeeName"]
			.as_str()
			.map(str::trim)
			.filter(|n| !n.is_empty())
			&& let Some(p) = self.named(e.id, name).await?
		{
			input.payee_id = Some(p.id);
			if a.on_budget && n < 0 {
				env = self.matching(e.id, p.id).await?;
				if let Some(k) = env {
					self.ensure_envelope(e.id, k).await?
				}
			}
		}
		Ok((input, env))
	}
	pub(super) async fn import(&mut self, v: &Value) -> Result<Value> {
		let a = self.bank(id(v, "accountId")?).await?;
		let e = self.book(a.entity_id)?;
		let rows = v["rows"]
			.as_array()
			.ok_or_else(|| invalid("rows required"))?;
		if rows.len() > 1000 {
			return Err(invalid("An import accepts at most 1000 rows"));
		}
		if !rows.is_empty() {
			posting(&a)?;
			if a.closed_at.is_some() {
				return Err(invalid("A closed account rejects imported transactions"));
			}
			if e.archived_at.is_some() {
				return Err(invalid("An archived entity rejects imports"));
			}
			fx::exponent(&a.currency_code)?;
			fx::exponent(&e.base_currency_code)?;
		}
		let mut counts = HashMap::new();
		let ids = rows
			.iter()
			.map(|r| external(r, &mut counts))
			.collect::<Vec<_>>();
		let keys = ids
			.iter()
			.filter_map(|r| r.as_ref().ok().cloned())
			.collect::<Vec<_>>();
		let mut existing = HashSet::new();
		for batch in keys.chunks(400) {
			let stored = Transaction::query()
				.filter(|t| t.account_id.eq(a.id) & t.external_id.in_list(batch.to_vec()))
				.all(&self.tx)
				.await?;
			existing.extend(stored.into_iter().filter_map(|t| t.external_id));
		}
		let mut errors = vec![];
		let mut headers = Vec::new();
		let mut lines = Vec::new();
		for (i, (row, key)) in rows.iter().zip(ids).enumerate() {
			let key = match key {
				Ok(k) => k,
				Err(err) => {
					errors.push(format!("{i}: {}", err.message));
					continue;
				}
			};
			if existing.contains(&key) {
				continue;
			}
			let (mut input, env) = match self.candidate(&a, row).await {
				Ok(candidate) => candidate,
				Err(err) if err.status.is_client_error() => {
					errors.push(format!("{i}: {}", err.message));
					continue;
				}
				Err(err) => return Err(err),
			};
			if input.payee_id.is_none()
				&& let Some(name) = row["payeeName"]
					.as_str()
					.map(str::trim)
					.filter(|s| !s.is_empty())
			{
				input.payee_id = Some(self.create_payee(a.entity_id, name).await?.id);
			}
			input.external_id = Some(key.clone());
			let row = input.into_row();
			lines.push(simple_line(&row, env).into_row());
			self.delta(a.id, row.amount_minor);
			let c = Change::row(&row);
			if !self.changes.contains(&c) {
				self.changes.push(c)
			}
			existing.insert(key);
			headers.push(row);
		}
		let inserted = headers.len();
		if inserted > 0 {
			openbudget_db::insert_many_fast(&self.tx, headers).await?;
			openbudget_db::insert_many_fast(&self.tx, lines).await?;
		}
		Ok(
			json!({"insertedCount":inserted,"skippedDuplicateCount":rows.len()-inserted-errors.len(),"errors":errors}),
		)
	}
}
