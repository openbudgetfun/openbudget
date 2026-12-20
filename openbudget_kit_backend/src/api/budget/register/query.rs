use super::*;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

fn cursor(s: &str) -> Result<(Day, Tid)> {
	let bad = || invalid("Invalid transaction cursor");
	if s.len() > 100 {
		return Err(bad());
	}
	let text =
		String::from_utf8(URL_SAFE_NO_PAD.decode(s).map_err(|_| bad())?).map_err(|_| bad())?;
	let (date, key) = text.split_once('|').ok_or_else(bad)?;
	if date.len() != 10 || key.len() != 36 {
		return Err(bad());
	}
	let d = parse_timestamp(date).map_err(|_| bad())?;
	if d.year() < 1900 || d.date_naive().to_string() != date {
		return Err(bad());
	}
	Ok((d, parse_id(key, "transactionId").map_err(|_| bad())?))
}

impl Register {
	// Bound relation reads per batch independently of the number of splits.
	pub(super) async fn views(&self, rows: &[Transaction]) -> Result<Vec<Value>> {
		if rows.is_empty() {
			return Ok(vec![]);
		}
		let relation = || {
			#[cfg(test)]
			self.view_reads
				.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
			&self.tx
		};
		let ids = rows.iter().map(|t| t.id).collect::<Vec<_>>();
		let mut lines = HashMap::<_, Vec<_>>::new();
		for l in TransactionLine::query()
			.filter(|l| l.transaction_id.in_list(ids.clone()))
			.order_by(|l| l.sort_order.asc())
			.order_by(|l| l.id.asc())
			.all(relation())
			.await?
		{
			lines
				.entry(l.transaction_id)
				.or_default()
				.push(transaction_line_json(&l));
		}
		let books = self.books.keys().copied().collect::<Vec<_>>();
		let mut peer_ids = HashMap::new();
		for p in Transfer::query()
			.filter(|p| {
				p.from_transaction_id.in_list(ids.clone())
					| p.to_transaction_id.in_list(ids.clone())
			})
			.all(relation())
			.await?
		{
			let (a, b) = (p.from_transaction_id, p.to_transaction_id);
			for (k, other) in [(a, b), (b, a)] {
				if ids.contains(&k) && (a == b || peer_ids.insert(k, (other, p.id)).is_some()) {
					return Err(invalid("Ambiguous transfer link."));
				}
			}
		}
		let mut peers = HashMap::new();
		if !peer_ids.is_empty() {
			let keys = peer_ids.values().map(|p| p.0).collect::<Vec<_>>();
			for t in Transaction::query()
				.filter(|t| t.entity_id.in_list(books.clone()) & t.id.in_list(keys))
				.all(relation())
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
			.all(relation())
			.await?
			.into_iter()
			.map(|a| (a.id, a))
			.collect::<HashMap<_, _>>();
		let pids = rows.iter().filter_map(|t| t.payee_id).collect::<Vec<_>>();
		let mut payees = HashMap::new();
		if !pids.is_empty() {
			for p in Payee::query()
				.filter(|p| p.entity_id.in_list(books) & p.id.in_list(pids))
				.all(relation())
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
					.ok_or_else(|| missing("Account"))?;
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
				let header = full_header(t);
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
	pub(super) async fn view(&self, t: &Transaction) -> Result<Value> {
		Ok(self.views(std::slice::from_ref(t)).await?.remove(0))
	}
	pub(super) async fn query(&self, m: &str, v: &Value) -> Result<Value> {
		if m == "get" {
			return self.view(&self.row(id(v, "transactionId")?).await?).await;
		}
		let db = &self.tx;
		if m == "findDuplicates" {
			let a = self.bank(id(v, "accountId")?).await?;
			let d = day(v, "date")?;
			let n = number(v, "amountMinor")?;
			let start = d
				.checked_sub_days(Days::new(3))
				.ok_or_else(|| invalid("Invalid date"))?;
			let end = d
				.checked_add_days(Days::new(3))
				.ok_or_else(|| invalid("Invalid date"))?;
			let rows = Transaction::query()
				.filter(|t| {
					t.account_id.eq(a.id)
						& t.entity_id.eq(a.entity_id)
						& t.amount_minor.eq(n)
						& t.date.gte(start)
						& t.date.lte(end)
				})
				.order_by(|t| t.date.desc())
				.order_by(|t| t.id.desc())
				.limit(20)
				.all(db)
				.await?;
			return Ok(Value::Array(self.views(&rows).await?));
		}
		let v = v.get("query").unwrap_or(v);
		let k = id(v, "entityId")?;
		let limit = v["limit"].as_i64().unwrap_or(50);
		if !(1..=200).contains(&limit) {
			return Err(invalid("limit must be between 1 and 200"));
		}
		let mut after = string(v, "cursor").as_deref().map(cursor).transpose()?;
		let mut base = Transaction::query().filter(|t| t.entity_id.eq(k));
		if let Some(a) = optional(v, "accountId")? {
			if account(db, a).await?.entity_id != k {
				return Err(missing("Account"));
			}
			base = base.filter(|t| t.account_id.eq(a));
		}
		if let Some(p) = optional(v, "payeeId")? {
			if parties::payee(db, p).await?.entity_id != k {
				return Err(missing("Payee"));
			}
			base = base.filter(|t| t.payee_id.eq(Some(p)));
		}
		if !v["fromDate"].is_null() {
			let d = day(v, "fromDate")?;
			base = base.filter(|t| t.date.gte(d))
		}
		if !v["toDate"].is_null() {
			let d = day(v, "toDate")?;
			base = base.filter(|t| t.date.lte(d))
		}
		if !v["status"].is_null() {
			let s = status(v)?;
			base = base.filter(|t| t.status.eq(s))
		}
		let envelope = optional(v, "envelopeId")?;
		if let Some(env) = envelope {
			self.ensure_envelope(k, env)
				.await
				.map_err(|_| missing("Envelope"))?
		}
		let needle = string(v, "search").unwrap_or_default().to_lowercase();
		let uncoded = v["uncategorizedOnly"] == true;
		let on_budget = if uncoded {
			Account::query()
				.filter(|a| a.entity_id.eq(k) & a.on_budget.eq(true))
				.all(db)
				.await?
				.into_iter()
				.map(|a| a.id.to_string())
				.collect::<HashSet<_>>()
		} else {
			HashSet::new()
		};
		let mut items = Vec::new();
		let mut next = None;
		let batch = if uncoded || envelope.is_some() || !needle.is_empty() {
			200
		} else {
			limit + 1
		};
		loop {
			let mut q = base.clone();
			if let Some((date, key)) = after {
				q = q.filter(|t| t.date.lt(date) | (t.date.eq(date) & t.id.lt(key)))
			}
			let rows = q
				.order_by(|t| t.date.desc())
				.order_by(|t| t.id.desc())
				.limit(batch as u64)
				.all(db)
				.await?;
			if rows.is_empty() {
				break;
			}
			for (t, item) in rows.iter().zip(self.views(&rows).await?) {
				after = Some((t.date, t.id));
				let lines = item["lines"].as_array().unwrap();
				if envelope
					.is_some_and(|env| !lines.iter().any(|l| l["envelopeId"] == env.to_string()))
				{
					continue;
				}
				if uncoded
					&& (!on_budget.contains(&t.account_id.to_string())
						|| item["transferPeer"]["accountId"]
							.as_str()
							.is_some_and(|a| on_budget.contains(a))
						|| !lines.iter().any(|l| {
							l["amountMinor"].as_i64().is_some_and(|n| n < 0)
								&& l["envelopeId"].is_null()
						})) {
					continue;
				}
				if !needle.is_empty()
					&& ![
						Some(t.description.as_str()),
						t.memo.as_deref(),
						item["payeeName"].as_str(),
					]
					.into_iter()
					.flatten()
					.any(|s| s.to_lowercase().contains(&needle))
				{
					continue;
				}
				if items.len() == limit as usize {
					return Ok(json!({"items":items,"nextCursor":next}));
				}
				next = Some(URL_SAFE_NO_PAD.encode(format!("{}|{}", t.date.date_naive(), t.id)));
				items.push(item);
			}
			if rows.len() < batch as usize {
				break;
			}
		}
		Ok(json!({"items":items,"nextCursor":null}))
	}
}
