use super::fx::Price;
use super::writer::new_header;
use super::writer::posting;
use super::writer::simple_line;
use super::*;
use sha2::Digest;
use openbudget_db::Table;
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
		self.reconcile_but(v, &[]).await
	}

	/// [`Self::reconcile`], leaving `open` as it is and out of the cleared
	/// balance, even where the person has marked one cleared.
	pub(super) async fn reconcile_but(&mut self, v: &Value, open: &[Tid]) -> Result<Value> {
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
		let mut rows = Transaction::query()
			.filter(|t| {
				t.entity_id.eq(e.id)
					& t.account_id.eq(a.id)
					& t.date.lte(date)
					// The opening balance already holds what history did.
					& t.kind.ne(HISTORY.to_owned())
					& t.status
						.in_list(vec!["cleared".to_owned(), "reconciled".to_owned()])
			})
			.all(&self.tx)
			.await?;
		rows.retain(|t| !open.contains(&t.id));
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
					// Only this column: a whole-row save would write back a
					// stale balance or name another writer has changed.
					Account::update()
						.filter(|x| x.id.eq(a.id) & x.entity_id.eq(a.entity_id))
						.set(|x| x.reconciled_through_date, Some(date))
						.run(&self.tx)
						.await?;
					a.reconciled_through_date = Some(date);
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
	/// Inserts headers, skipping any whose account and external identifier
	/// are already stored, and returns the ids that were written.
	pub(super) async fn insert_new(&self, rows: &[Transaction]) -> Result<HashSet<Tid>> {
		let keep = |c: &str| !Transaction::GENERATED.contains(&c);
		let columns = Transaction::COLUMNS
			.iter()
			.filter(|c| keep(c))
			.map(|c| format!("\"{c}\""))
			.collect::<Vec<_>>()
			.join(",");
		let sqlite = self.tx.dialect() == Dialect::Sqlite;
		let mut stored = HashSet::new();
		for chunk in rows.chunks(40) {
			let mut args = Vec::new();
			let mut groups = Vec::new();
			for row in chunk {
				let values = row
					.to_values()
					.map_err(|e| ApiError::internal(e.to_string()))?;
				let mut slots = Vec::new();
				for (_, value) in Transaction::COLUMNS.iter().zip(values).filter(|(c, _)| keep(c)) {
					args.push(value);
					slots.push(if sqlite {
						format!("?{}", args.len())
					} else {
						format!("${}", args.len())
					});
				}
				groups.push(format!("({})", slots.join(",")));
			}
			let sql = format!(
				"INSERT INTO \"transaction\" ({columns}) VALUES {} \
				 ON CONFLICT (account_id, external_id) DO NOTHING RETURNING id",
				groups.join(",")
			);
			for row in self.tx.fetch(Statement { sql, args }).await? {
				let key = match row.into_iter().next() {
					Some(openbudget_db::Value::Uuid(u)) => Some(u),
					Some(openbudget_db::Value::Bytes(b)) => Uuid::from_slice(&b).ok(),
					Some(openbudget_db::Value::Text(t)) => t.parse().ok(),
					_ => None,
				}
				.ok_or_else(|| ApiError::internal("Invalid inserted transaction id"))?;
				stored.insert(Id::from_uuid(key));
			}
		}
		Ok(stored)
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
		// The row shape requires a description, as the earlier protocol did.
		if let Some(i) = rows.iter().position(|r| !r["description"].is_string()) {
			return Err(invalid(format!("rows[{i}].description is required")));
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
					self.missing_rates.extend(fx::missing_day(&err));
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
			existing.insert(key);
			headers.push(row);
		}
		// The unique index on account and identifier has the final word, so
		// two writers can never store one identifier twice; a row it turns
		// away counts as a duplicate instead of failing the import.
		let stored = self.insert_new(&headers).await?;
		let inserted = stored.len();
		for row in headers.iter().filter(|t| stored.contains(&t.id)) {
			self.delta(a.id, row.amount_minor);
			let c = Change::row(row);
			if !self.changes.contains(&c) {
				self.changes.push(c)
			}
		}
		lines.retain(|l| stored.contains(&l.transaction_id));
		if !lines.is_empty() {
			openbudget_db::insert_many_fast(&self.tx, lines).await?;
		}
		Ok(
			json!({"insertedCount":inserted,"skippedDuplicateCount":rows.len()-inserted-errors.len(),"errors":errors}),
		)
	}
}
