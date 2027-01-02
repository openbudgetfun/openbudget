//! What a statement's review needs to know before anything is imported,
//! answered for a whole batch of rows: which of them look like movements the
//! account already has, and where each payee's spending goes. The number of
//! statements depends on how many lists of distinct amounts and payees the
//! batch makes, never on its rows.
use super::parties::Env;
use super::parties::Pid;
use super::query::Page;
use super::query::near;
use super::statements::MAX_ROWS;
use super::*;
use leptoskit_db::Column;
use std::collections::BTreeMap;

/// The most values one `IN` list holds.
const LIST: usize = 400;

fn read<T: Column>(value: Option<openbudget_db::Value>) -> Result<T> {
	T::from_value(value.unwrap_or(openbudget_db::Value::Null))
		.map_err(|err| ApiError::internal(err.to_string()))
}

fn in_list(q: &mut Page, ids: &[Pid]) -> String {
	ids.iter()
		.map(|id| q.arg(openbudget_db::Value::Uuid(id.uuid())))
		.collect::<Vec<_>>()
		.join(",")
}

impl Register {
	/// The batch form of `findDuplicates`, `findMatchingEnvelope` and
	/// `lastUsedEnvelopeId`, with the same answers. `duplicates` holds the
	/// places of the rows that have a movement of the same amount within three
	/// days on the account. `categories` names each payee's envelope: its
	/// enabled rule's, or the one it was last filed under. A payee with
	/// neither, or from outside the account's budget, is left out.
	pub(super) async fn review_import(&self, v: &Value) -> Result<Value> {
		let a = self.bank(id(v, "accountId")?).await?;
		let rows = v["rows"]
			.as_array()
			.ok_or_else(|| invalid("rows required"))?;
		let payees = match &v["payeeIds"] {
			Value::Null => &[][..],
			ids => ids
				.as_array()
				.ok_or_else(|| invalid("payeeIds must be a list"))?,
		};
		if rows.len() > MAX_ROWS || payees.len() > MAX_ROWS {
			return Err(invalid(format!(
				"A review accepts at most {MAX_ROWS} rows and {MAX_ROWS} payees"
			)));
		}
		let rows = rows
			.iter()
			.enumerate()
			.map(|(i, row)| {
				day(row, "date")
					.and_then(|date| Ok((date, number(row, "amountMinor")?)))
					.map_err(|err| invalid(format!("rows[{i}]: {}", err.message)))
			})
			.collect::<Result<Vec<_>>>()?;
		let mut payees = payees
			.iter()
			.map(|id| parse_id(id.as_str().unwrap_or_default(), "payeeIds"))
			.collect::<Result<Vec<Pid>>>()?;
		payees.sort_by_key(Id::uuid);
		payees.dedup();
		let duplicates = self.already_here(&a, &rows).await?;
		let categories = self.usual_envelopes(a.entity_id, &payees).await?;
		Ok(json!({"duplicates": duplicates, "categories": categories}))
	}

	/// The places of the rows `findDuplicates` would find something for.
	async fn already_here(&self, a: &Account, rows: &[(Day, i64)]) -> Result<Vec<usize>> {
		let spans = rows
			.iter()
			.map(|(date, _)| near(*date))
			.collect::<Result<Vec<_>>>()?;
		let (Some(first), Some(last)) = (
			spans.iter().map(|(start, _)| *start).min(),
			spans.iter().map(|(_, end)| *end).max(),
		) else {
			return Ok(vec![]);
		};
		let mut amounts = rows.iter().map(|(_, amount)| *amount).collect::<Vec<_>>();
		amounts.sort_unstable();
		amounts.dedup();
		let mut stored: HashMap<i64, Vec<Day>> = HashMap::new();
		for amounts in amounts.chunks(LIST) {
			let mut q = Page::new(self.tx.dialect());
			let account = q.arg(openbudget_db::Value::Uuid(a.id.uuid()));
			let book = q.arg(openbudget_db::Value::Uuid(a.entity_id.uuid()));
			let from = q.arg(openbudget_db::Value::Timestamp(first));
			let to = q.arg(openbudget_db::Value::Timestamp(last));
			let list = amounts
				.iter()
				.map(|amount| q.arg(openbudget_db::Value::Int(*amount)))
				.collect::<Vec<_>>()
				.join(",");
			let sql = format!(
				"SELECT DISTINCT t.amount_minor, t.date FROM \"transaction\" t WHERE t.account_id={account} \
				 AND t.entity_id={book} AND t.date>={from} AND t.date<={to} AND t.amount_minor IN ({list}) \
				 ORDER BY t.date"
			);
			for row in self.tx.fetch(Statement { sql, args: q.args }).await? {
				let mut row = row.into_iter();
				stored
					.entry(read(row.next())?)
					.or_default()
					.push(read(row.next())?);
			}
		}
		Ok(rows
			.iter()
			.zip(spans)
			.enumerate()
			.filter(|(_, ((_, amount), (start, end)))| {
				stored.get(amount).is_some_and(|dates| {
					// Dates are in order, so the first one not too early decides.
					dates
						.get(dates.partition_point(|date| date < start))
						.is_some_and(|date| date <= end)
				})
			})
			.map(|(i, _)| i)
			.collect())
	}

	/// Each payee's envelope: what `findMatchingEnvelope` answers, and what
	/// `lastUsedEnvelopeId` does where that answers none.
	async fn usual_envelopes(&self, k: Book, payees: &[Pid]) -> Result<BTreeMap<String, String>> {
		let mut found: HashMap<Pid, Env> = HashMap::new();
		for ids in payees.chunks(LIST) {
			let ruled = TransactionRule::query()
				.filter(|r| {
					r.entity_id.eq(k) & r.payee_id.in_list(ids.to_vec()) & r.enabled.eq(true)
				})
				.all(&self.tx)
				.await?
				.into_iter()
				.map(|r| (r.payee_id, r.envelope_id))
				.collect::<Vec<_>>();
			found.extend(self.own(k, ruled).await?);
			let unruled = ids
				.iter()
				.filter(|id| !found.contains_key(id))
				.copied()
				.collect::<Vec<_>>();
			if unruled.is_empty() {
				continue;
			}
			let mut q = Page::new(self.tx.dialect());
			let book = q.arg(openbudget_db::Value::Uuid(k.uuid()));
			let list = in_list(&mut q, &unruled);
			// The latest movement with a filed line decides, and in a split
			// its largest line, in the order `last_used` breaks ties.
			let sql = format!(
				"SELECT x.payee_id, x.envelope_id FROM (SELECT t.payee_id, l.envelope_id, ROW_NUMBER() OVER \
				 (PARTITION BY t.payee_id ORDER BY t.date DESC, t.id DESC, ABS(l.amount_minor) DESC, \
				 l.envelope_id, l.id) AS place FROM \"transaction\" t JOIN payee p ON p.id=t.payee_id \
				 AND p.entity_id=t.entity_id JOIN transaction_line l ON l.transaction_id=t.id \
				 WHERE t.entity_id={book} AND t.payee_id IN ({list}) AND l.envelope_id IS NOT NULL) x \
				 WHERE x.place=1"
			);
			let mut used = vec![];
			for row in self.tx.fetch(Statement { sql, args: q.args }).await? {
				let mut row = row.into_iter();
				used.push((read(row.next())?, read(row.next())?));
			}
			found.extend(self.own(k, used).await?);
		}
		Ok(found
			.into_iter()
			.map(|(payee, env)| (payee.to_string(), env.to_string()))
			.collect())
	}

	/// The pairs whose envelope belongs to the budget.
	async fn own(&self, k: Book, pairs: Vec<(Pid, Env)>) -> Result<Vec<(Pid, Env)>> {
		if pairs.is_empty() {
			return Ok(pairs);
		}
		let own = Envelope::query()
			.filter(|e| {
				e.entity_id.eq(k)
					& e.id
						.in_list(pairs.iter().map(|(_, env)| *env).collect::<Vec<_>>())
			})
			.all(&self.tx)
			.await?
			.into_iter()
			.map(|e| e.id)
			.collect::<HashSet<_>>();
		Ok(pairs
			.into_iter()
			.filter(|(_, env)| own.contains(env))
			.collect())
	}
}
