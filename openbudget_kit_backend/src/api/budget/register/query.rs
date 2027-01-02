use super::*;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use openbudget_db::BankEntry;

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

/// The first and last day a movement of one amount may be on to look like
/// the same movement as one on `d`.
pub(super) fn near(d: Day) -> Result<(Day, Day)> {
	d.checked_sub_days(Days::new(3))
		.zip(d.checked_add_days(Days::new(3)))
		.ok_or_else(|| invalid("Invalid date"))
}

/// What a page of rows shows beside the rows themselves.
#[derive(Default)]
struct Relations {
	lines: HashMap<Tid, Vec<TransactionLineWire>>,
	/// Each transfer leg's other leg and the transfer's id.
	peer_ids: HashMap<Tid, (Tid, Id<Transfer>)>,
	/// The other legs the caller may read.
	peers: HashMap<Tid, Transaction>,
	accounts: HashMap<Id<Account>, Account>,
	payees: HashMap<(Book, Id<Payee>), String>,
	/// What a linked bank said of a row beyond the row itself.
	bank: HashMap<Tid, BankEntry>,
}

impl Register {
	/// Reads the relations of the transactions `ids`, whose payees are
	/// `payees`. The number of reads does not depend on how many rows or
	/// splits there are. Those that need nothing from another leave
	/// together; only a page with transfers waits a second time.
	async fn relations(&self, ids: &[Tid], payees: Vec<Id<Payee>>) -> Result<Relations> {
		let relation = || {
			#[cfg(test)]
			self.view_reads
				.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
			&self.tx
		};
		let books = self.books.keys().copied().collect::<Vec<_>>();
		let (lines, transfers, accounts, payees, bank) = tokio::try_join!(
			async {
				Ok::<_, ApiError>(
					TransactionLine::query()
						.filter(|l| l.transaction_id.in_list(ids.to_vec()))
						.order_by(|l| l.sort_order.asc())
						.order_by(|l| l.id.asc())
						.all(relation())
						.await?,
				)
			},
			async {
				Ok(Transfer::query()
					.filter(|p| {
						p.from_transaction_id.in_list(ids.to_vec()) | p.to_transaction_id.in_list(ids.to_vec())
					})
					.all(relation())
					.await?)
			},
			async { Ok(Account::query().filter(|a| a.entity_id.in_list(books.clone())).all(relation()).await?) },
			async {
				if payees.is_empty() {
					return Ok(vec![]);
				}
				Ok(Payee::query()
					.filter(|p| p.entity_id.in_list(books.clone()) & p.id.in_list(payees))
					.all(relation())
					.await?)
			},
			async {
				Ok(BankEntry::query()
					.filter(|b| {
						b.transaction_id.in_list(ids.to_vec())
							& (b.category.is_not_null() | b.original_amount_minor.is_not_null())
					})
					.all(relation())
					.await?)
			},
		)?;
		let mut out = Relations {
			accounts: accounts.into_iter().map(|a| (a.id, a)).collect(),
			payees: payees
				.into_iter()
				.map(|p| ((p.entity_id, p.id), p.name))
				.collect(),
			bank: bank
				.into_iter()
				.filter_map(|b| Some((b.transaction_id?, b)))
				.collect(),
			..Relations::default()
		};
		for l in lines {
			out.lines
				.entry(l.transaction_id)
				.or_default()
				.push(transaction_line_json(&l));
		}
		for p in transfers {
			let (a, b) = (p.from_transaction_id, p.to_transaction_id);
			for (k, other) in [(a, b), (b, a)] {
				if ids.contains(&k) && (a == b || out.peer_ids.insert(k, (other, p.id)).is_some()) {
					return Err(invalid("Ambiguous transfer link."));
				}
			}
		}
		if out.peer_ids.is_empty() {
			return Ok(out);
		}
		let keys = out.peer_ids.values().map(|p| p.0).collect::<Vec<_>>();
		for t in Transaction::query()
			.filter(|t| t.id.in_list(keys))
			.all(relation())
			.await?
		{
			out.peers.insert(t.id, t);
		}
		// The other leg of a transfer between budgets shows when the caller
		// can read its budget, and stays hidden otherwise.
		let mut others = vec![];
		for k in out.peers.values().map(|t| t.entity_id).collect::<HashSet<_>>() {
			if !self.readable(k).await? {
				out.peers.retain(|_, t| t.entity_id != k);
			} else if !self.books.contains_key(&k) {
				others.push(k);
			}
		}
		if !others.is_empty() {
			let keys = out.peers.values().map(|t| t.account_id).collect::<Vec<_>>();
			for a in Account::query()
				.filter(|a| a.entity_id.in_list(others) & a.id.in_list(keys))
				.all(relation())
				.await?
			{
				out.accounts.insert(a.id, a);
			}
		}
		Ok(out)
	}
	pub(in crate::api) async fn views(&self, rows: &[Transaction]) -> Result<Vec<Value>> {
		if rows.is_empty() {
			return Ok(vec![]);
		}
		let ids = rows.iter().map(|t| t.id).collect::<Vec<_>>();
		let payees = rows.iter().filter_map(|t| t.payee_id).collect();
		Self::shown(rows, self.relations(&ids, payees).await?)
	}
	fn shown(rows: &[Transaction], relations: Relations) -> Result<Vec<Value>> {
		let Relations {
			mut lines,
			peer_ids,
			peers,
			accounts,
			payees,
			mut bank,
		} = relations;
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
				let mut view = json!({
				"transaction": header,
				"lines": lines.remove(&t.id).unwrap_or_default(),
				"accountCurrencyCode": a.currency_code,
				"accountName": a.name,
				"payeeName": name,
				"transferPeer": peer
				});
				// Most rows have none, so it is left out rather than null.
				if let Some(said) = bank.remove(&t.id) {
					if let Some(category) = said.category {
						view["bankCategory"] = json!(category);
					}
					if let Some((amount, currency)) =
						said.original_amount_minor.zip(said.original_currency_code)
					{
						view["originalAmountMinor"] = json!(amount);
						view["originalCurrencyCode"] = json!(currency);
					}
				}
				Ok(view)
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
			let (start, end) = near(d)?;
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
			"SELECT t.id, t.payee_id FROM \"transaction\" t JOIN account a ON a.id=t.account_id \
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
			// to another on-budget account of the same budget, or is history,
			// which the plan does not wait for.
			q.and(
				"a.on_budget AND t.kind<>'history' AND EXISTS (SELECT 1 FROM transaction_line l \
				 WHERE l.transaction_id=t.id AND l.envelope_id IS NULL AND l.amount_minor<0) \
				 AND NOT EXISTS (SELECT 1 FROM transfer tf JOIN \"transaction\" peer ON peer.id=\
				 CASE WHEN tf.from_transaction_id=t.id THEN tf.to_transaction_id \
				 ELSE tf.from_transaction_id END JOIN account pa ON pa.id=peer.account_id \
				 WHERE (tf.from_transaction_id=t.id OR tf.to_transaction_id=t.id) \
				 AND peer.entity_id=t.entity_id AND pa.on_budget)"
					.into(),
			);
		}
		if v["filedAutomatically"] == true {
			q.and(format!(
				"EXISTS (SELECT 1 FROM transaction_line l WHERE l.transaction_id=t.id \
				 AND {})",
				super::sorting::not_their_choice(),
			));
		}
		if let Some((date, key)) = after {
			let d = q.arg(openbudget_db::Value::Timestamp(date));
			let x = q.arg(openbudget_db::Value::Uuid(key.uuid()));
			q.and(format!("(t.date<{d} OR (t.date={d} AND t.id<{x}))"));
		}
		let sql = format!("{} ORDER BY t.date DESC, t.id DESC LIMIT {}", q.sql, limit + 1);
		let key = |value: &openbudget_db::Value| match value {
			openbudget_db::Value::Uuid(u) => Some(*u),
			openbudget_db::Value::Bytes(b) => Uuid::from_slice(b).ok(),
			openbudget_db::Value::Text(t) => t.parse().ok(),
			_ => None,
		};
		let mut ids = Vec::new();
		let mut payees = Vec::new();
		let mut found = db.fetch(Statement { sql, args: q.args }).await?;
		let more = found.len() > limit as usize;
		found.truncate(limit as usize);
		for row in found {
			ids.push(Id::<Transaction>::from_uuid(
				key(&row[0]).ok_or_else(|| ApiError::internal("Invalid transaction id"))?,
			));
			payees.extend(key(&row[1]).map(Id::<Payee>::from_uuid));
		}
		if ids.is_empty() {
			return Ok(json!({"items":[],"nextCursor":null}));
		}
		let (rows, relations) = tokio::try_join!(
			async {
				Ok(Transaction::query()
					.filter(|t| t.entity_id.eq(k) & t.id.in_list(ids.clone()))
					.all(db)
					.await?)
			},
			self.relations(&ids, payees),
		)?;
		let mut rows = rows.into_iter().map(|t| (t.id, t)).collect::<HashMap<_, _>>();
		let rows = ids
			.iter()
			.filter_map(|key| rows.remove(key))
			.collect::<Vec<_>>();
		let next = rows
			.last()
			.filter(|_| more && rows.len() == ids.len())
			.map(|t| URL_SAFE_NO_PAD.encode(format!("{}|{}", t.date.date_naive(), t.id)));
		Ok(json!({"items":Self::shown(&rows, relations)?,"nextCursor":next}))
	}
}

/// A page query under construction, with placeholders numbered for the
/// dialect.
pub(super) struct Page {
	pub(super) sql: String,
	pub(super) args: Vec<openbudget_db::Value>,
	sqlite: bool,
}
impl Page {
	pub(super) fn new(dialect: Dialect) -> Self {
		Self {
			sql: String::new(),
			args: vec![],
			sqlite: dialect == Dialect::Sqlite,
		}
	}
	pub(super) fn arg(&mut self, value: openbudget_db::Value) -> String {
		self.args.push(value);
		let mark = if self.sqlite { '?' } else { '$' };
		format!("{mark}{}", self.args.len())
	}
	pub(super) fn and(&mut self, predicate: String) {
		self.sql.push_str(" AND ");
		self.sql.push_str(&predicate);
	}
}
