use super::feed::counted;
use super::fx::Price;
use super::*;
use openbudget_db::BY_RULE;
use openbudget_db::Journal;
use openbudget_db::LedgerAccount;
use openbudget_db::LedgerPeriodLock;
use openbudget_db::NewAuditEvent;
use openbudget_db::TAKEN_BACK;

pub(super) fn posting(a: &Account) -> Result<()> {
	// Older native accounts used "manual" for a transaction-backed balance.
	// An account the reports value from valuations takes no movements, the
	// same classification net worth uses.
	if !matches!(a.balance_source.as_str(), "transactions" | "manual")
		|| super::super::reports::valuation_account(a)
	{
		return Err(ApiError {
			code: "StateError",
			..invalid("Transaction writes require a transactions account")
		});
	}
	Ok(())
}

#[derive(Default, PartialEq)]
struct Line {
	amount: i64,
	envelope: Option<Id<Envelope>>,
	ledger: Option<Uuid>,
	tax: Option<String>,
	business: Option<i32>,
	sales: Option<i64>,
	memo: Option<String>,
}
impl Line {
	fn parse(v: &Value) -> Result<Self> {
		let amount = number(v, "amountMinor")?;
		safe(amount.into(), "line.amountMinor")?;
		let business = if !v["businessUsePercent"].is_null() {
			let n = number(v, "businessUsePercent")?;
			if !(0..=100).contains(&n) {
				return Err(invalid("businessUsePercent must be between 0 and 100"));
			}
			Some(n as i32)
		} else {
			None
		};
		let sales = if !v["salesTaxMinor"].is_null() {
			let n = number(v, "salesTaxMinor")?;
			if n != 0 && (n.signum() != amount.signum() || n.unsigned_abs() > amount.unsigned_abs())
			{
				return Err(invalid(
					"salesTaxMinor must share the line sign and fit inside it",
				));
			}
			Some(n)
		} else {
			None
		};
		Ok(Self {
			amount,
			envelope: optional(v, "envelopeId")?,
			ledger: optional::<LedgerAccount>(v, "ledgerAccountId")?.map(|l| l.uuid()),
			tax: v["taxCategoryCode"]
				.as_str()
				.map(str::trim)
				.filter(|s| !s.is_empty())
				.map(str::to_owned),
			business,
			sales,
			memo: string(v, "memo"),
		})
	}
	fn matches(&self, l: &TransactionLine) -> bool {
		self.amount == l.amount_minor
			&& self.envelope == l.envelope_id
			&& self.ledger == l.ledger_account_id
			&& self.tax == l.tax_category_code
			&& self.business == l.business_use_percent
			&& self.sales == l.sales_tax_minor
			&& self.memo == l.memo
	}
}

/// How the one line an edit writes was filed, when it replaces one that
/// OpenBudget filed. Changing something else leaves that as it was; clearing
/// the envelope takes it back, and then the payee's rule does not fill it
/// again.
fn kept_filing(lines: &[Line], before: &[TransactionLine]) -> Option<String> {
	let [was] = before else { return None };
	let filing = was.filing.as_ref()?;
	match lines {
		[] if filing == TAKEN_BACK => Some(filing.clone()),
		[line] if line.envelope == was.envelope_id => Some(filing.clone()),
		[line] if line.envelope.is_none() => Some(TAKEN_BACK.to_owned()),
		_ => None,
	}
}

pub(super) fn new_header(
	a: &Account,
	date: Day,
	n: i64,
	p: Price,
	v: &Value,
) -> Result<NewTransaction> {
	Ok(NewTransaction {
		entity_id: a.entity_id,
		account_id: a.id,
		date,
		amount_minor: n,
		base_amount_minor: p.base,
		fx_rate: p.rate,
		fx_rate_date: p.date,
		fx_rate_source: p.source,
		kind: "standard".into(),
		// As in the earlier server, create and update may set "reconciled"
		// directly, outside reconciliation and the setStatus guard.
		status: status(v)?,
		flag: flag(v)?,
		payee_id: None,
		description: string(v, "description").unwrap_or_default(),
		memo: string(v, "memo"),
		external_id: None,
		recurring_transaction_id: None,
		revision: 0,
	})
}
pub(super) fn simple_line(t: &Transaction, env: Option<Id<Envelope>>) -> NewTransactionLine {
	NewTransactionLine {
		transaction_id: t.id,
		amount_minor: t.amount_minor,
		base_amount_minor: t.base_amount_minor,
		envelope_id: env,
		ledger_account_id: None,
		tax_category_code: None,
		business_use_percent: None,
		sales_tax_minor: None,
		memo: None,
		sort_order: 0,
		filing: None,
	}
}

impl Register {
	pub(super) async fn open_period(&self, e: &Entity, d: Day) -> Result<()> {
		if e.accounting_mode == "ledger"
			&& LedgerPeriodLock::query()
				.filter(|l| l.entity_id.eq(e.id) & l.lock_date.gte(d))
				.first(&self.tx)
				.await?
				.is_some()
		{
			return Err(invalid("The entity period lock rejects this date"));
		}
		Ok(())
	}
	pub(super) async fn unposted(&self, t: &Transaction) -> Result<()> {
		if t.external_id.is_some()
			&& Journal::query()
				.filter(|j| {
					j.entity_id.eq(t.entity_id)
						& j.source_transaction_id.eq(Some(t.id))
						& j.status.eq("posted".to_owned())
				})
				.first(&self.tx)
				.await?
				.is_some()
		{
			return Err(invalid(
				"Reverse the linked book entry before changing this movement.",
			));
		}
		Ok(())
	}
	pub(super) async fn lines(&self, k: Tid) -> Result<Vec<TransactionLine>> {
		Ok(TransactionLine::query()
			.filter(|l| l.transaction_id.eq(k))
			.order_by(|l| l.sort_order.asc())
			.order_by(|l| l.id.asc())
			.all(&self.tx)
			.await?)
	}
	pub(super) async fn audit(
		&self,
		t: &Transaction,
		lines: &[TransactionLine],
		new_book: Book,
		action: &str,
	) -> Result<i64> {
		let k = if self.book(t.entity_id)?.accounting_mode == "ledger" {
			t.entity_id
		} else if self.book(new_book)?.accounting_mode == "ledger" {
			new_book
		} else {
			return Ok(0);
		};
		self.event(t, lines, k, action).insert(&self.tx).await?;
		Ok(1)
	}
	/// The entry in the history of the book `k` that says what `t` was
	/// before a change.
	pub(super) fn event(
		&self,
		t: &Transaction,
		lines: &[TransactionLine],
		k: Book,
		action: &str,
	) -> NewAuditEvent {
		let before = json!({
		"transaction": full_header(t),
		"lines": lines.iter().map(transaction_line_json).collect::<Vec<_>>()
		});
		NewAuditEvent {
			entity_id: k,
			actor_id: self.user,
			action: action.into(),
			subject_type: Some("transaction".into()),
			subject_id: Some(t.id.uuid()),
			payload_json: json!({"before":before}).to_string(),
		}
	}
	/// Writes the lines of `t`. `before` is what an edit replaces.
	async fn allocate(
		&self,
		a: &Account,
		t: &Transaction,
		mut lines: Vec<Line>,
		before: &[TransactionLine],
	) -> Result<()> {
		let e = self.book(a.entity_id)?;
		let mut filing = kept_filing(&lines, before);
		if lines.is_empty() {
			lines.push(Line {
				amount: t.amount_minor,
				..Line::default()
			})
		}
		if lines.len() == 1
			&& lines[0].envelope.is_none()
			&& a.on_budget
			&& t.amount_minor < 0
			&& filing.is_none()
			&& let Some(pid) = t.payee_id
		{
			lines[0].envelope = self.matching(e.id, pid).await?;
			filing = lines[0].envelope.map(|_| BY_RULE.to_owned());
		}
		if lines.iter().map(|l| i128::from(l.amount)).sum::<i128>() != i128::from(t.amount_minor) {
			return Err(invalid("Transaction lines must sum exactly to amountMinor"));
		}
		let mut largest = 0;
		let mut bases = Vec::new();
		for (i, l) in lines.iter().enumerate() {
			if let Some(env) = l.envelope {
				self.ensure_envelope(e.id, env).await?;
				if !a.on_budget {
					return Err(invalid("An off-budget account cannot use envelopes"));
				}
			}
			if let Some(key) = l.ledger {
				if e.accounting_mode != "ledger" {
					return Err(invalid("Ledger coding is allowed only in ledger mode"));
				}
				let ledger = LedgerAccount::query()
					.filter(|x| x.id.eq(Id::from_uuid(key)))
					.first(&self.tx)
					.await?
					.ok_or_else(|| missing("Ledger account"))?;
				if ledger.entity_id != e.id {
					return Err(ApiError::forbidden(
						"Ledger account belongs to another entity",
					));
				}
				if ledger.archived_at.is_some() {
					return Err(invalid("An archived ledger account rejects new lines"));
				}
				if a.ledger_account_id == Some(key) {
					return Err(invalid(
						"A transaction cannot code to its own ledger account",
					));
				}
			}
			if let Some(code) = &l.tax {
				catalogue::validate(e, code)?
			}
			if l.amount.abs() > lines[largest].amount.abs() {
				largest = i
			}
			bases.push(fx::convert(
				l.amount,
				&t.fx_rate,
				&a.currency_code,
				&e.base_currency_code,
			)?);
		}
		// Apply the rounding residue once to the first largest absolute split.
		let total = bases.iter().copied().map(i128::from).sum::<i128>();
		bases[largest] = safe(
			i128::from(bases[largest]) + i128::from(t.base_amount_minor) - total,
			"A converted line",
		)?;
		for (i, (l, base)) in lines.into_iter().zip(bases).enumerate() {
			if l.amount == 0 && base == 0 {
				return Err(invalid("Every line needs a non-zero amount"));
			}
			NewTransactionLine {
				transaction_id: t.id,
				amount_minor: l.amount,
				base_amount_minor: base,
				envelope_id: l.envelope,
				ledger_account_id: l.ledger,
				tax_category_code: l.tax,
				business_use_percent: l.business,
				sales_tax_minor: l.sales,
				memo: l.memo,
				sort_order: i as i32,
				filing: filing.take(),
			}
			.insert(&self.tx)
			.await?;
		}
		Ok(())
	}
	pub(super) async fn write(&mut self, m: &str, args: &Value) -> Result<Value> {
		self.write_with_source(m, args, None).await
	}

	pub(super) async fn write_with_source(
		&mut self,
		m: &str,
		args: &Value,
		external: Option<String>,
	) -> Result<Value> {
		let v = args.get("input").unwrap_or(args);
		let a = self.bank(id(v, "accountId")?).await?;
		let e = self.book(a.entity_id)?;
		posting(&a)?;
		let date = day(v, "date")?;
		writable_date(e, date, false)?;
		let n = safe(number(v, "amountMinor")?.into(), "amountMinor")?;
		let manual = v["fxRate"].as_str();
		let lines = v["lines"]
			.as_array()
			.into_iter()
			.flatten()
			.map(Line::parse)
			.collect::<Result<Vec<_>>>()?;
		let old = if m == "update" {
			Some(self.row(id(args, "transactionId")?).await?)
		} else {
			None
		};
		let mut material = true;
		let mut reprice = true;
		let mut stored = vec![];
		if let Some(t) = &old {
			if t.entity_id != e.id {
				return Err(invalid(
					"A transaction can move only between accounts of one entity",
				));
			}
			posting(&self.bank(t.account_id).await?)?;
			if t.account_id != a.id && a.closed_at.is_some() {
				return Err(invalid("A closed account rejects moved transactions"));
			}
			stored = self.lines(t.id).await?;
			let changed = manual
				.map(fx::decimal)
				.transpose()?
				.is_some_and(|s| fx::simplified(&s) != fx::simplified(&t.fx_rate));
			reprice = changed || t.account_id != a.id || t.date != date || t.amount_minor != n;
			material = reprice
				|| (!lines.is_empty()
					&& (lines.len() != stored.len()
						|| lines.iter().zip(&stored).any(|(l, s)| !l.matches(s))));
			if material {
				if t.status == "reconciled" {
					return Err(invalid(
						"A reconciled transaction unlocks before money can change",
					));
				}
				if link(&self.tx, t.id).await?.is_some() {
					return Err(invalid(
						"A transfer leg changes only through updateTransfer",
					));
				}
				self.unposted(t).await?;
				self.open_period(e, t.date).await?;
			}
		} else if a.closed_at.is_some() {
			return Err(invalid("A closed account rejects new transactions"));
		}
		if material {
			self.open_period(e, date).await?
		}
		let payee = if let Some(pid) = optional(v, "payeeId")? {
			if parties::payee(&self.tx, pid).await?.entity_id != e.id {
				return Err(ApiError::forbidden("Payee belongs to another entity"));
			}
			Some(pid)
		} else if let Some(name) = v["payeeName"]
			.as_str()
			.map(str::trim)
			.filter(|s| !s.is_empty())
		{
			Some(self.create_payee(e.id, name).await?.id)
		} else {
			None
		};
		let price = match &old {
			Some(t) if !reprice => Price::stored(t),
			_ => Price::resolve(&self.tx, &a, e, n, date, manual).await?,
		};
		let mut input = new_header(&a, date, n, price, v)?;
		input.payee_id = payee;
		input.external_id = external;
		let row = if let Some(t) = &old {
			let mut row = t.clone();
			row.account_id = a.id;
			row.date = date;
			row.amount_minor = n;
			row.base_amount_minor = input.base_amount_minor;
			row.fx_rate = input.fx_rate;
			row.fx_rate_date = input.fx_rate_date;
			row.fx_rate_source = input.fx_rate_source;
			row.status = input.status;
			row.flag = input.flag;
			row.description = input.description;
			row.memo = input.memo;
			row.payee_id = payee;
			row.kind = self.kind_at(t, a.id, date).await?;
			if material {
				row.revision += self.audit(t, &stored, e.id, "transactionEdited").await?;
				for l in &stored {
					l.clone().destroy(&self.tx).await?;
				}
			}
			row.save(&self.tx).await?;
			row
		} else {
			input.insert(&self.tx).await?
		};
		if material {
			self.allocate(&a, &row, lines, &stored).await?
		}
		if let Some(t) = &old {
			self.delta(t.account_id, -counted(t))
		}
		self.delta(a.id, counted(&row));
		self.changed(&row, old.as_ref());
		if let Some(t) = old.as_ref().filter(|t| t.kind == "openingBalance")
			&& (t.date != row.date || t.account_id != row.account_id)
		{
			self.sort_history(t.account_id).await?;
			if t.account_id != row.account_id {
				self.sort_history(row.account_id).await?;
			}
		}
		self.view(&row).await
	}
	pub(super) async fn delete(&mut self, k: Tid) -> Result<Value> {
		let mut rows = vec![self.row(k).await?];
		let pair = link(&self.tx, k).await?;
		if let Some(p) = &pair {
			rows.push(
				self.row(if k == p.from_transaction_id {
					p.to_transaction_id
				} else {
					p.from_transaction_id
				})
				.await?,
			)
		}
		for t in &rows {
			self.unposted(t).await?;
			if t.status == "reconciled" {
				return Err(invalid("A reconciled transaction unlocks before deletion"));
			}
			self.open_period(self.book(t.entity_id)?, t.date).await?;
			posting(&self.bank(t.account_id).await?)?;
			self.audit(
				t,
				&self.lines(t.id).await?,
				t.entity_id,
				"transactionDeleted",
			)
			.await?;
		}
		if let Some(p) = pair {
			p.destroy(&self.tx).await?;
		}
		for t in &rows {
			crate::api::books::unlink_for_transactions(&self.tx, t.entity_id, &[t.id]).await?;
		}
		for t in rows {
			self.delta(t.account_id, -counted(&t));
			self.changed(&t, None);
			t.destroy(&self.tx).await?;
		}
		Ok(Value::Null)
	}
	/// Deletes every listed transaction or none of them, each as `delete`
	/// does, and answers how many went.
	pub(super) async fn delete_many(&mut self, v: &Value) -> Result<Value> {
		let ids = bulk_ids(v)?;
		for k in &ids {
			self.delete(*k).await?;
		}
		Ok(json!(ids.len()))
	}
	pub(super) async fn bulk(&mut self, m: &str, v: &Value) -> Result<Value> {
		let status = match m {
			"bulkSetStatus" if v["status"].is_null() => "cleared".into(),
			"setStatus" if v["status"].is_null() => return Err(invalid("status is required")),
			_ => status(v)?,
		};
		if m != "setFlag" && status == "reconciled" {
			return Err(invalid("Reconciled status is set only by reconciliation"));
		}
		let flag = flag(v)?;
		let mut count = 0;
		for key in bulk_ids(v)? {
			let mut t = self.row(key).await?;
			if m == "setFlag" {
				if t.flag == flag {
					continue;
				}
				t.flag = flag.clone()
			} else {
				if t.status == status {
					continue;
				}
				t.status = status.clone()
			}
			t.save(&self.tx).await?;
			let c = Change::row(&t);
			if !self.changes.contains(&c) {
				self.changes.push(c)
			}
			count += 1;
		}
		Ok(if m == "bulkSetStatus" {
			json!({"updatedCount":count})
		} else {
			json!(count)
		})
	}
}
