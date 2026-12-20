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
		let mut books = self.books.keys().copied().collect::<Vec<_>>();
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
				.filter(|t| t.id.in_list(keys))
				.all(relation())
				.await?
			{
				peers.insert(t.id, t);
			}
		}
		// The other leg of a transfer between budgets shows when the caller
		// can read its budget, and stays hidden otherwise.
		let mut seen = HashMap::new();
		for k in peers.values().map(|t| t.entity_id).collect::<HashSet<_>>() {
			let readable = self.readable(k).await?;
			if readable && !books.contains(&k) {
				books.push(k)
			}
			seen.insert(k, readable);
		}
		peers.retain(|_, t| seen[&t.entity_id]);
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
		let limit = if v["limit"].is_null() {
			50
		} else {
			number(v, "limit")?
		};
		if !(1..=200).contains(&limit) {
			return Err(invalid("limit must be between 1 and 200"));
		}
		let after = string(v, "cursor").as_deref().map(cursor).transpose()?;
		// One query selects the page's ids, so ownership and every filter
		// apply before a row is loaded and a sparse filter never walks the
		// whole register in batches.
		let mut q = Page::new(db.dialect());
		let key = q.arg(openbudget_db::Value::Uuid(k.uuid()));
		q.sql = format!(
			"SELECT t.id FROM \"transaction\" t JOIN account a ON a.id=t.account_id \
			 LEFT JOIN payee p ON p.id=t.payee_id AND p.entity_id=t.entity_id \
			 WHERE t.entity_id={key}"
		);
		if let Some(a) = optional::<Account>(v, "accountId")? {
			if account(db, a).await?.entity_id != k {
				return Err(missing("Account"));
			}
			let x = q.arg(openbudget_db::Value::Uuid(a.uuid()));
			q.and(format!("t.account_id={x}"));
		}
		if let Some(env) = optional::<Envelope>(v, "envelopeId")? {
			self.ensure_envelope(k, env)
				.await
				.map_err(|_| missing("Envelope"))?;
			let x = q.arg(openbudget_db::Value::Uuid(env.uuid()));
			q.and(format!(
				"EXISTS (SELECT 1 FROM transaction_line l WHERE l.transaction_id=t.id \
				 AND l.envelope_id={x})"
			));
		}
		if let Some(pid) = optional::<Payee>(v, "payeeId")? {
			if parties::payee(db, pid).await?.entity_id != k {
				return Err(missing("Payee"));
			}
			let x = q.arg(openbudget_db::Value::Uuid(pid.uuid()));
			q.and(format!("t.payee_id={x}"));
		}
		if !v["fromDate"].is_null() {
			let x = q.arg(openbudget_db::Value::Timestamp(day(v, "fromDate")?));
			q.and(format!("t.date>={x}"));
		}
		if !v["toDate"].is_null() {
			let x = q.arg(openbudget_db::Value::Timestamp(day(v, "toDate")?));
			q.and(format!("t.date<={x}"));
		}
		if !v["status"].is_null() {
			let x = q.arg(openbudget_db::Value::Text(status(v)?));
			q.and(format!("t.status={x}"));
		}
		if let Some(needle) = string(v, "search").filter(|s| !s.is_empty()) {
			// A user's %, _ or \ matches itself; the surrounding % are the
			// only wildcards.
			let pattern = format!(
				"%{}%",
				needle
					.replace('\\', "\\\\")
					.replace('%', "\\%")
					.replace('_', "\\_")
			);
			let x = q.arg(openbudget_db::Value::Text(pattern));
			let like = if db.dialect() == Dialect::Postgres {
				"ILIKE"
			} else {
				"LIKE"
			};
			q.and(format!(
				"(t.description {like} {x} ESCAPE '\\' OR t.memo {like} {x} ESCAPE '\\' \
				 OR p.name {like} {x} ESCAPE '\\')"
			));
		}
		if v["uncategorizedOnly"] == true {
			// An on-budget outflow with an uncoded line, unless it moves money
			// to another on-budget account of the same budget.
			q.and(
				"a.on_budget AND EXISTS (SELECT 1 FROM transaction_line l \
				 WHERE l.transaction_id=t.id AND l.envelope_id IS NULL AND l.amount_minor<0) \
				 AND NOT EXISTS (SELECT 1 FROM transfer tf JOIN \"transaction\" peer ON peer.id=\
				 CASE WHEN tf.from_transaction_id=t.id THEN tf.to_transaction_id \
				 ELSE tf.from_transaction_id END JOIN account pa ON pa.id=peer.account_id \
				 WHERE (tf.from_transaction_id=t.id OR tf.to_transaction_id=t.id) \
				 AND peer.entity_id=t.entity_id AND pa.on_budget)"
					.into(),
			);
		}
		if let Some((date, key)) = after {
			let d = q.arg(openbudget_db::Value::Timestamp(date));
			let x = q.arg(openbudget_db::Value::Uuid(key.uuid()));
			q.and(format!("(t.date<{d} OR (t.date={d} AND t.id<{x}))"));
		}
		let sql = format!("{} ORDER BY t.date DESC, t.id DESC LIMIT {}", q.sql, limit + 1);
		let mut ids = Vec::new();
		for row in db.fetch(Statement { sql, args: q.args }).await? {
			ids.push(Id::<Transaction>::from_uuid(
				match row.into_iter().next() {
					Some(openbudget_db::Value::Uuid(u)) => Some(u),
					Some(openbudget_db::Value::Bytes(b)) => Uuid::from_slice(&b).ok(),
					Some(openbudget_db::Value::Text(t)) => t.parse().ok(),
					_ => None,
				}
				.ok_or_else(|| ApiError::internal("Invalid transaction id"))?,
			));
		}
		let more = ids.len() > limit as usize;
		ids.truncate(limit as usize);
		let mut rows = Transaction::query()
			.filter(|t| t.entity_id.eq(k) & t.id.in_list(ids.clone()))
			.all(db)
			.await?
			.into_iter()
			.map(|t| (t.id, t))
			.collect::<HashMap<_, _>>();
		let rows = ids
			.iter()
			.filter_map(|key| rows.remove(key))
			.collect::<Vec<_>>();
		let next = rows
			.last()
			.filter(|_| more && rows.len() == ids.len())
			.map(|t| URL_SAFE_NO_PAD.encode(format!("{}|{}", t.date.date_naive(), t.id)));
		Ok(json!({"items":self.views(&rows).await?,"nextCursor":next}))
	}
}

/// A page query under construction, with placeholders numbered for the
/// dialect.
struct Page {
	sql: String,
	args: Vec<openbudget_db::Value>,
	sqlite: bool,
}
impl Page {
	fn new(dialect: Dialect) -> Self {
		Self {
			sql: String::new(),
			args: vec![],
			sqlite: dialect == Dialect::Sqlite,
		}
	}
	fn arg(&mut self, value: openbudget_db::Value) -> String {
		self.args.push(value);
		let mark = if self.sqlite { '?' } else { '$' };
		format!("{mark}{}", self.args.len())
	}
	fn and(&mut self, predicate: String) {
		self.sql.push_str(" AND ");
		self.sql.push_str(&predicate);
	}
}
