use super::fx::Price;
use super::writer::new_header;
use super::writer::posting;
use super::writer::simple_line;
use super::*;

fn positive(v: &Value, key: &str) -> Result<i64> {
	let n = number(v, key)?;
	if !(1..=MAX_SAFE_MINOR).contains(&n) {
		return Err(invalid(format!(
			"{key} must be positive and within the safe minor-unit range"
		)));
	}
	Ok(n)
}
impl Register {
	pub(super) async fn transfer(&mut self, m: &str, args: &Value) -> Result<Value> {
		let v = args.get("input").unwrap_or(args);
		let amount = positive(v, "fromAmountMinor")?;
		let explicit = (!v["toAmountMinor"].is_null())
			.then(|| positive(v, "toAmountMinor"))
			.transpose()?;
		let from = self.bank(id(v, "fromAccountId")?).await?;
		let to = self.bank(id(v, "toAccountId")?).await?;
		if from.id == to.id {
			return Err(invalid("A transfer needs two different accounts"));
		}
		let date = day(v, "date")?;
		let source = self.book(from.entity_id)?;
		let dest = self.book(to.entity_id)?;
		for a in [&from, &to] {
			posting(a)?;
			if a.closed_at.is_some() {
				return Err(invalid("A closed account rejects transfers"));
			}
			let e = self.book(a.entity_id)?;
			if e.archived_at.is_some() {
				return Err(invalid("An archived entity rejects transfers"));
			}
			writable_date(e, date, false)?;
		}
		let env = optional(v, "envelopeId")?;
		if let Some(k) = env {
			if !from.on_budget {
				return Err(invalid("An off-budget transfer cannot use an envelope"));
			}
			if source.id == dest.id && to.on_budget {
				return Err(invalid("An internal transfer cannot use an envelope"));
			}
			self.ensure_envelope(source.id, k).await?;
		}
		let old = if m == "updateTransfer" {
			let pair = pair(&self.tx, id(args, "transferId")?).await?;
			Some([
				self.row(pair.from_transaction_id).await?,
				self.row(pair.to_transaction_id).await?,
			])
		} else {
			None
		};
		let same = old.as_ref().is_some_and(|[f, t]| {
			f.account_id == from.id
				&& t.account_id == to.id
				&& f.date == date
				&& t.date == date
				&& f.amount_minor == -amount
		});
		let receive = if from.currency_code == to.currency_code {
			if explicit.is_some_and(|n| n != amount) {
				return Err(invalid("A same-currency transfer moves the same amount"));
			}
			amount
		} else if let Some(n) = explicit {
			n
		} else if let Some(rows) = old.as_ref().filter(|_| same) {
			rows[1].amount_minor
		} else if v["useMarketRate"] == true {
			let (rate, _) =
				fx::market(&self.tx, &from.currency_code, &to.currency_code, date).await?;
			let n = fx::convert(amount, &rate, &from.currency_code, &to.currency_code)?;
			if n <= 0 {
				return Err(invalid(
					"The market conversion rounds to a non-positive amount",
				));
			}
			n
		} else {
			return Err(invalid(
				"A cross-currency transfer needs toAmountMinor or useMarketRate",
			));
		};
		let reprice = !same
			|| old
				.as_ref()
				.is_none_or(|rows| rows[1].amount_minor != receive);
		let mut lines = [vec![], vec![]];
		if let Some(rows) = &old {
			for (i, t) in rows.iter().enumerate() {
				if self.book(t.entity_id)?.archived_at.is_some() {
					return Err(invalid("An archived entity rejects transfers"));
				}
				if self.bank(t.account_id).await?.entity_id != t.entity_id {
					return Err(invalid("The transfer changed concurrently; retry the edit"));
				}
				lines[i] = self.lines(t.id).await?;
			}
		}
		let material =
			reprice || lines[0].len() != 1 || lines[1].len() != 1 || lines[0][0].envelope_id != env;
		let status = status(v)?;
		if m != "importTransfer"
			&& status == "reconciled"
			&& old
				.as_ref()
				.is_none_or(|rows| rows.iter().any(|t| t.status != "reconciled"))
		{
			return Err(invalid("Reconciled status is set only by reconciliation"));
		}
		if material {
			for t in old.iter().flatten() {
				if t.status == "reconciled" {
					return Err(invalid(
						"A reconciled transfer unlocks before money can change",
					));
				}
				self.open_period(self.book(t.entity_id)?, t.date).await?;
				self.unposted(t).await?;
			}
			self.open_period(source, date).await?;
			if source.id != dest.id {
				self.open_period(dest, date).await?
			}
		}
		// Within one book anchor the base total to the base-currency leg, or
		// the outgoing leg when both are foreign. Never round the opposite base.
		let prices = if let Some([a, b]) = old.as_ref().filter(|_| !reprice) {
			[Price::stored(a), Price::stored(b)]
		} else if source.id != dest.id
			|| (from.currency_code == source.base_currency_code
				&& to.currency_code == dest.base_currency_code)
		{
			[
				Price::resolve(&self.tx, &from, source, -amount, date, None).await?,
				Price::resolve(&self.tx, &to, dest, receive, date, None).await?,
			]
		} else if to.currency_code == dest.base_currency_code {
			let b = Price::resolve(&self.tx, &to, dest, receive, date, None).await?;
			[Price::implied(&from, source, -amount, -b.base, date)?, b]
		} else {
			let a = Price::resolve(&self.tx, &from, source, -amount, date, None).await?;
			let b = Price::implied(&to, dest, receive, -a.base, date)?;
			[a, b]
		};
		let mut result = Vec::new();
		for (i, price) in prices.into_iter().enumerate() {
			let (a, n, envelope) = if i == 0 {
				(&from, -amount, env)
			} else {
				(&to, receive, None)
			};
			let before = old.as_ref().map(|rows| &rows[i]);
			let t = if let Some(t) = before {
				let mut row = t.clone();
				if material {
					row.revision += self
						.audit(t, &lines[i], a.entity_id, "transactionEdited")
						.await?
				}
				if row.entity_id != a.entity_id {
					row.payee_id = None
				}
				row.entity_id = a.entity_id;
				row.account_id = a.id;
				row.amount_minor = n;
				row.date = date;
				row.base_amount_minor = price.base;
				row.fx_rate = price.rate;
				row.fx_rate_source = price.source;
				row.fx_rate_date = price.date;
				row.memo = string(v, "memo");
				row.status = status.clone();
				row.save(&self.tx).await?;
				self.delta(t.account_id, -t.amount_minor);
				row
			} else {
				let mut input = new_header(a, date, n, price, v)?;
				if m == "importTransfer" && i == 1 && !v["toStatus"].is_null() {
					input.status = super::status(&json!({"status": v["toStatus"]}))?;
				}
				input.insert(&self.tx).await?
			};
			if lines[i].len() == 1 {
				let l = &mut lines[i][0];
				l.amount_minor = n;
				l.base_amount_minor = t.base_amount_minor;
				l.envelope_id = envelope;
				l.sort_order = 0;
				l.save(&self.tx).await?;
			} else {
				for line in lines[i].drain(..) {
					line.destroy(&self.tx).await?;
				}
				simple_line(&t, envelope).insert(&self.tx).await?;
			}
			self.delta(a.id, n);
			self.changed(&t, before);
			result.push(t);
		}
		if old.is_none() {
			NewTransfer {
				from_transaction_id: result[0].id,
				to_transaction_id: result[1].id,
			}
			.insert(&self.tx)
			.await?;
		}
		Ok(Value::Array(self.views(&result).await?))
	}
}
