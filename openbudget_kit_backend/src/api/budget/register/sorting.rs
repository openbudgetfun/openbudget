//! Payments nobody has put in an envelope yet: reading them payee by payee,
//! filing them, and taking back what was filed without asking.
//!
//! `openbudget_core::sorting` decides; this reads what it decides from, and
//! writes the answer on the payment's own line as an edit would, so the plan,
//! the books' history and live updates follow. A line filed here without
//! asking, or by a connected AI app, says so in `filing`. That is what makes it
//! possible to take back, and keeps it out of what the person's own choices
//! say.
//!
//! Only a plain payment is ever filed: one uncoded line, money out of an
//! on-budget account, not a transfer, not split and not in a closed or booked
//! period. The number of reads never depends on how many payments there are.
//!
//! A reconciled payment is the one exception to the register's rule that it
//! unlocks before its lines change. Reconciling says the amount and the day
//! agree with the bank, and nothing about which envelope paid, so a person who
//! reconciles a year of payments can still sort them. The exception is no
//! wider than that: only `envelope_id` and `filing` are written, only on a
//! line with no envelope or to take back one filed without asking. The
//! amount, the day, the payee and the reconciled mark are not touched, and
//! changing an envelope the person chose still needs an unlock.

use super::feed::CHUNK;
use super::parties::Env;
use super::parties::Pid;
use super::query::Page;
use super::*;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use openbudget_core::sorting;
use openbudget_core::sorting::Decision;
use openbudget_core::sorting::Filed;
use openbudget_core::sorting::Past;
use openbudget_core::sorting::Why;
use openbudget_db::BY_APP;
use openbudget_db::BY_HISTORY;
use openbudget_db::BY_RULE;
use openbudget_db::NOT_THEIR_CHOICE;
use openbudget_db::TAKEN_BACK;
use openbudget_db::Value as Sql;
use std::cmp::Reverse;

/// How many of a group's payments the list shows, the latest first.
const SAMPLES: usize = 3;

/// Leaves out transfers. Every query here names the transaction `t`.
const NO_TRANSFER: &str = "NOT EXISTS (SELECT 1 FROM transfer tf \
	WHERE tf.from_transaction_id=t.id OR tf.to_transaction_id=t.id)";

/// Why the payment `t` with the line `l` cannot be filed: see [`Held`].
const HELD: &str = "CASE WHEN t.kind NOT IN ('standard','history') \
	OR l.amount_minor<>t.amount_minor \
	OR l.ledger_account_id IS NOT NULL OR EXISTS (SELECT 1 FROM transaction_line o \
	WHERE o.transaction_id=t.id AND o.id<>l.id) THEN 2 \
	WHEN EXISTS (SELECT 1 FROM ledger_period_lock c \
	WHERE c.entity_id=t.entity_id AND c.lock_date>=t.date) \
	OR (t.external_id IS NOT NULL AND EXISTS (SELECT 1 FROM journal j \
	WHERE j.source_transaction_id=t.id AND j.entity_id=t.entity_id \
	AND j.status='posted')) THEN 1 ELSE 0 END";

/// The payments `t` that leave an on-budget account, with their lines `l`.
const SPENDING: &str = "FROM \"transaction\" t JOIN account a ON a.id=t.account_id \
	JOIN transaction_line l ON l.transaction_id=t.id \
	WHERE a.on_budget AND t.amount_minor<0 AND l.amount_minor<0";

/// When the latest payment that nobody has sorted arrived in each budget, of
/// those that came by themselves, from a bank or a schedule, and were both
/// made and added since `since`. Rows of a pasted statement or an import were
/// brought in by someone who is looking at them.
pub(crate) async fn arrived_unsorted(
	db: &impl Read,
	since: Day,
) -> Result<HashMap<Book, Day>> {
	let mut q = Page::new(db.dialect());
	let made = q.arg(Sql::Timestamp(since));
	let added = q.arg(Sql::Timestamp(since));
	q.sql = format!(
		"SELECT DISTINCT t.id {SPENDING} AND {NO_TRANSFER} AND t.kind='standard' \
		 AND ((t.external_id IS NOT NULL AND t.external_id NOT LIKE 'csv:%') \
		 OR t.recurring_transaction_id IS NOT NULL) \
		 AND l.envelope_id IS NULL AND {HELD}=0 AND t.date>={made} AND t.created_at>={added}"
	);
	let ids = db
		.fetch(Statement {
			sql: q.sql,
			args: q.args,
		})
		.await?
		.iter()
		.map(|row| some_key(&row[0]))
		.collect::<Result<Vec<Tid>>>()?;
	let mut latest = HashMap::new();
	for ids in ids.chunks(CHUNK) {
		for t in Transaction::query()
			.filter(|t| t.id.in_list(ids.to_vec()))
			.all(db)
			.await?
		{
			let at = latest.entry(t.entity_id).or_insert(t.created_at);
			*at = t.created_at.max(*at);
		}
	}
	Ok(latest)
}

/// Picks the lines `l` whose envelope the person did not choose.
pub(super) fn not_their_choice() -> String {
	format!(
		"l.envelope_id IS NOT NULL AND l.filing IN ('{}')",
		NOT_THEIR_CHOICE.join("','")
	)
}

/// Whom a payment went to: its payee or, for a row with none, what it says.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Whom {
	Payee(Pid),
	Called(String),
}

impl Whom {
	fn new(payee: Option<Pid>, description: &str) -> Self {
		payee.map_or_else(|| Self::Called(description.to_owned()), Self::Payee)
	}

	/// The one a request names, which must be in the budget `k`.
	async fn named(register: &Register, k: Book, v: &Value) -> Result<Option<Self>> {
		if let Some(pid) = optional::<Payee>(v, "payeeId")? {
			if parties::payee(&register.tx, pid).await?.entity_id != k {
				return Err(missing("Payee"));
			}
			return Ok(Some(Self::Payee(pid)));
		}
		Ok(string(v, "description").map(Self::Called))
	}
}

/// Why a payment cannot be filed from here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
	No,
	/// In a closed period, or booked.
	Locked,
	/// Split, coded to the books, or not an ordinary payment.
	Other,
}

struct Payment {
	id: Tid,
	line: Uuid,
	account: Bank,
	whom: Whom,
	description: String,
	history: bool,
	date: NaiveDate,
	amount: i64,
	base: i64,
	currency: String,
	account_name: String,
	/// Where it is now, and the mark on it.
	spot: Spot,
	bank_category: Option<String>,
	held: Held,
}

impl Payment {
	/// Whether it was filed for the person and they took that back.
	fn taken_back(&self) -> bool {
		self.spot.filing.as_deref() == Some(TAKEN_BACK)
	}
}

/// The envelope a payment is in, if any, and the mark that says who chose.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Spot {
	envelope: Option<Uuid>,
	filing: Option<String>,
}

impl Spot {
	fn new(envelope: Option<Env>, filing: Option<&str>) -> Self {
		Self {
			envelope: envelope.map(|envelope| envelope.uuid()),
			filing: filing.map(str::to_owned),
		}
	}

	fn write(&self) -> Value {
		let envelope = self.envelope.map(Env::from_uuid);
		json!({"envelopeId": envelope, "filing": self.filing})
	}

	/// Only a spot that sorting itself leaves a payment in: no envelope, or
	/// one that carries its mark. With `chosen`, also one the person chose.
	fn read(v: &Value, chosen: bool) -> Result<Self> {
		let spot = Self::new(optional(v, "envelopeId")?, string(v, "filing").as_deref());
		let known = match (&spot.envelope, spot.filing.as_deref()) {
			(None, mark) => mark.is_none_or(|mark| mark == TAKEN_BACK),
			(Some(_), None) => chosen,
			(Some(_), Some(mark)) => NOT_THEIR_CHOICE.contains(&mark),
		};
		known
			.then_some(spot)
			.ok_or_else(|| invalid("That cannot be undone"))
	}
}

/// Which payments to read.
enum Which<'a> {
	/// Those with no envelope.
	Unsorted,
	/// Those whose envelope the person did not choose.
	Automatic,
	/// Those in one spot.
	At(&'a Spot),
}

fn undecodable(value: &Sql) -> ApiError {
	ApiError::internal(format!("A payment did not decode: {value:?}"))
}
fn key<T>(value: &Sql) -> Result<Option<Id<T>>> {
	let found = match value {
		Sql::Null => return Ok(None),
		Sql::Uuid(u) => Some(*u),
		Sql::Bytes(b) => Uuid::from_slice(b).ok(),
		Sql::Text(t) => t.parse().ok(),
		_ => None,
	};
	found
		.map(|u| Some(Id::from_uuid(u)))
		.ok_or_else(|| undecodable(value))
}
fn some_key<T>(value: &Sql) -> Result<Id<T>> {
	key(value)?.ok_or_else(|| undecodable(value))
}
fn text(value: &Sql) -> Result<Option<String>> {
	match value {
		Sql::Null => Ok(None),
		Sql::Text(t) => Ok(Some(t.clone())),
		_ => Err(undecodable(value)),
	}
}
fn some_text(value: &Sql) -> Result<String> {
	text(value)?.ok_or_else(|| undecodable(value))
}
fn int(value: &Sql) -> Result<i64> {
	match value {
		Sql::Int(n) => Ok(*n),
		_ => Err(undecodable(value)),
	}
}
fn count(value: &Sql) -> Result<u32> {
	u32::try_from(int(value)?).map_err(|_| undecodable(value))
}
fn calendar(value: &Sql) -> Result<NaiveDate> {
	some_text(value)?.parse().map_err(|_| undecodable(value))
}

/// Where a payment of `base` minor units goes without asking, and the mark it
/// carries.
pub(super) fn files(past: &Past<Env>, base: i64) -> Option<(Env, &'static str)> {
	let Decision::File {
		envelope,
		why,
		up_to_minor,
	} = sorting::decide(past)
	else {
		return None;
	};
	(i128::from(base).abs() <= i128::from(up_to_minor)).then_some((
		envelope,
		if why == Why::Rule {
			BY_RULE
		} else {
			BY_HISTORY
		},
	))
}

/// The past of someone never filed before.
fn stranger(whom: &Whom) -> Past<Env> {
	Past {
		payee: matches!(whom, Whom::Payee(_)),
		..Past::default()
	}
}

/// The reason for a decision, in words for the person.
fn reason(why: &Why) -> String {
	match why {
		Why::Rule => "You have a rule for this payee.".into(),
		Why::RuleOff => "You have a rule for this payee, and it is turned off.".into(),
		Why::Filed { times: 1, of: 1 } => "You put the only earlier payment there.".into(),
		Why::Filed { times, of } if times == of => {
			format!("You put all {of} earlier payments there.")
		}
		Why::Filed { times, of } => format!("You put {times} of {of} earlier payments there."),
		Why::Similar { payee } => format!("You put payments to {payee} there."),
		Why::Bank { category } => format!("Your bank calls this {}.", category.replace('_', " ")),
	}
}

/// What a budget's own filing says about names and bank categories it has
/// not met yet. It only ever suggests.
struct Hints<'a> {
	/// Payees with a usual envelope, by the first word of their name.
	names: HashMap<String, Vec<(Vec<String>, &'a str, Env, u32)>>,
	categories: HashMap<String, Env>,
	/// Visible envelopes, by the words of their name.
	envelopes: HashMap<Vec<String>, Env>,
}

impl Hints<'_> {
	fn similar(&self, name: &str) -> Option<(String, Env)> {
		let words = sorting::stem(name);
		self.names
			.get(words.first()?)?
			.iter()
			.filter(|(other, ..)| sorting::alike(&words, other))
			.max_by_key(|(other, name, _, times)| (*other == words, *times, Reverse(*name)))
			.map(|(_, name, envelope, _)| ((*name).to_owned(), *envelope))
	}
	fn bank(&self, category: &str) -> Option<(String, Env)> {
		self.categories
			.get(category)
			.or_else(|| self.envelopes.get(&sorting::stem(category)))
			.map(|envelope| (category.to_owned(), *envelope))
	}
}

/// The payments to one payee.
#[derive(Default)]
struct Group {
	payments: Vec<Payment>,
	locked: usize,
}

impl Register {
	/// One read, counted in tests.
	async fn ask(&self, page: Page) -> Result<Vec<Vec<Sql>>> {
		#[cfg(test)]
		self.view_reads
			.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
		Ok(self
			.tx
			.fetch(Statement {
				sql: page.sql,
				args: page.args,
			})
			.await?
			.into_iter()
			.map(|row| row.iter().cloned().collect())
			.collect())
	}

	fn date_text(&self) -> &'static str {
		match self.tx.dialect() {
			Dialect::Postgres => "to_char(t.date AT TIME ZONE 'UTC','YYYY-MM-DD')",
			Dialect::Sqlite => "substr(t.date,1,10)",
		}
	}

	/// The payments of `k`, the latest first. With `whom`, only theirs; with
	/// `as_of`, only those the register had by then.
	async fn payments(
		&self,
		k: Book,
		which: Which<'_>,
		whom: Option<&Whom>,
		as_of: Option<Day>,
	) -> Result<Vec<Payment>> {
		let mut q = Page::new(self.tx.dialect());
		let book = q.arg(Sql::Uuid(k.uuid()));
		q.sql = format!(
			"SELECT t.id, l.id, t.account_id, t.payee_id, t.description, t.kind, {date}, \
			 t.amount_minor, t.base_amount_minor, a.currency_code, a.name, l.filing, \
			 (SELECT MIN(b.category) FROM bank_entry b WHERE b.transaction_id=t.id), \
			 {HELD}, l.envelope_id {SPENDING} AND t.entity_id={book} AND {NO_TRANSFER}",
			date = self.date_text(),
		);
		let which = match which {
			Which::Unsorted => "l.envelope_id IS NULL".into(),
			Which::Automatic => not_their_choice(),
			Which::At(spot) => {
				let envelope = spot.envelope.map_or_else(
					|| "l.envelope_id IS NULL".to_owned(),
					|envelope| format!("l.envelope_id={}", q.arg(Sql::Uuid(envelope))),
				);
				let filing = spot.filing.as_ref().map_or_else(
					|| "l.filing IS NULL".to_owned(),
					|filing| format!("l.filing={}", q.arg(Sql::Text(filing.clone()))),
				);
				format!("{envelope} AND {filing}")
			}
		};
		q.and(which);
		match whom {
			Some(Whom::Payee(pid)) => {
				let x = q.arg(Sql::Uuid(pid.uuid()));
				q.and(format!("t.payee_id={x}"));
			}
			Some(Whom::Called(description)) => {
				let x = q.arg(Sql::Text(description.clone()));
				q.and(format!("t.payee_id IS NULL AND t.description={x}"));
			}
			None => {}
		}
		if let Some(as_of) = as_of {
			let x = q.arg(Sql::Timestamp(as_of));
			q.and(format!("t.created_at<={x}"));
		}
		q.sql.push_str(" ORDER BY t.date DESC, t.id DESC");
		let mut seen = HashSet::new();
		let mut out = Vec::new();
		for row in self.ask(q).await? {
			let id: Tid = some_key(&row[0])?;
			// A split with two uncoded lines is one payment.
			if !seen.insert(id) {
				continue;
			}
			let description = some_text(&row[4])?;
			out.push(Payment {
				id,
				line: some_key::<TransactionLine>(&row[1])?.uuid(),
				account: some_key(&row[2])?,
				whom: Whom::new(key(&row[3])?, &description),
				description,
				history: text(&row[5])?.as_deref() == Some(HISTORY),
				date: calendar(&row[6])?,
				amount: int(&row[7])?,
				base: int(&row[8])?,
				currency: some_text(&row[9])?,
				account_name: some_text(&row[10])?,
				spot: Spot {
					envelope: key::<Envelope>(&row[14])?.map(|envelope| envelope.uuid()),
					filing: text(&row[11])?,
				},
				bank_category: text(&row[12])?,
				held: match int(&row[13])? {
					0 => Held::No,
					1 => Held::Locked,
					_ => Held::Other,
				},
			});
		}
		Ok(out)
	}

	/// How the person filed earlier payments: to these payees or, without
	/// `payees`, to everyone in `k`.
	pub(super) async fn past(
		&self,
		k: Book,
		payees: Option<&[Pid]>,
	) -> Result<HashMap<Whom, Past<Env>>> {
		// A long list would be more to send than the whole budget's totals.
		let payees = payees.filter(|payees| payees.len() <= CHUNK);
		if payees.is_some_and(<[Pid]>::is_empty) {
			return Ok(HashMap::new());
		}
		let among = |q: &mut Page, column: &str| {
			if let Some(payees) = payees {
				let marks = payees
					.iter()
					.map(|pid| q.arg(Sql::Uuid(pid.uuid())))
					.collect::<Vec<_>>();
				q.and(format!("{column} IN ({})", marks.join(",")));
			}
		};
		let mut rules = Page::new(self.tx.dialect());
		let book = rules.arg(Sql::Uuid(k.uuid()));
		rules.sql = format!(
			"SELECT r.payee_id, CASE WHEN e.id IS NULL OR e.is_hidden OR c.is_hidden \
			 THEN NULL ELSE r.envelope_id END, CASE WHEN r.enabled THEN 1 ELSE 0 END \
			 FROM transaction_rule r LEFT JOIN envelope e ON e.id=r.envelope_id \
			 LEFT JOIN category c ON c.id=e.category_id WHERE r.entity_id={book}"
		);
		among(&mut rules, "r.payee_id");
		let mut filed = Page::new(self.tx.dialect());
		let book = filed.arg(Sql::Uuid(k.uuid()));
		filed.sql = format!(
			"SELECT t.payee_id, CASE WHEN t.payee_id IS NULL THEN t.description ELSE '' END, \
			 CASE WHEN e.id IS NULL OR e.is_hidden OR c.is_hidden OR EXISTS (SELECT 1 \
			 FROM transaction_line o WHERE o.transaction_id=t.id AND o.id<>l.id) \
			 THEN NULL ELSE l.envelope_id END, \
			 CASE WHEN l.filing='{TAKEN_BACK}' THEN 1 ELSE 0 END, COUNT(DISTINCT t.id), \
			 COUNT(DISTINCT {date}), MAX(-t.base_amount_minor), MAX({date}) \
			 FROM \"transaction\" t JOIN transaction_line l ON l.transaction_id=t.id \
			 LEFT JOIN envelope e ON e.id=l.envelope_id \
			 LEFT JOIN category c ON c.id=e.category_id \
			 WHERE t.entity_id={book} AND t.amount_minor<0 \
			 AND t.kind IN ('standard','history') AND {NO_TRANSFER} \
			 AND ((l.envelope_id IS NOT NULL AND l.filing IS NULL) OR l.filing='{TAKEN_BACK}')",
			date = self.date_text(),
		);
		among(&mut filed, "t.payee_id");
		filed.sql.push_str(" GROUP BY 1,2,3,4");
		let mut out: HashMap<Whom, Past<Env>> = HashMap::new();
		for row in self.ask(rules).await? {
			let whom = Whom::Payee(some_key(&row[0])?);
			let past = out.entry(whom.clone()).or_insert_with(|| stranger(&whom));
			past.rule = Some(sorting::Rule {
				envelope: key(&row[1])?,
				enabled: int(&row[2])? == 1,
			});
		}
		for row in self.ask(filed).await? {
			let whom = Whom::new(key(&row[0])?, &some_text(&row[1])?);
			if whom == Whom::Called(String::new()) {
				continue;
			}
			let past = out.entry(whom.clone()).or_insert_with(|| stranger(&whom));
			let times = count(&row[4])?;
			if int(&row[3])? == 1 {
				past.taken_back += times;
			} else if let Some(envelope) = key(&row[2])? {
				past.filed.push(Filed {
					envelope,
					times,
					days: count(&row[5])?,
					largest_minor: int(&row[6])?,
					last: calendar(&row[7])?,
				});
			} else {
				past.elsewhere += times;
			}
		}
		Ok(out)
	}

	/// The uncategorised payments to file without asking, by envelope and
	/// mark. One the person took out of an envelope stays out.
	async fn known(
		&self,
		k: Book,
		as_of: Option<Day>,
	) -> Result<Vec<((Env, &'static str), Vec<Payment>)>> {
		let payments = self.payments(k, Which::Unsorted, None, as_of).await?;
		let past = self.past(k, None).await?;
		let mut out: HashMap<_, Vec<Payment>> = HashMap::new();
		for payment in payments {
			if let Some(place) = past
				.get(&payment.whom)
				.and_then(|past| unasked(&payment, past))
			{
				out.entry(place).or_default().push(payment);
			}
		}
		let mut out = out.into_iter().collect::<Vec<_>>();
		out.sort_by_key(|((envelope, filing), _)| (envelope.uuid(), *filing));
		Ok(out)
	}

	/// Puts `payments`, which this register just read as free to change, in
	/// `envelope`, or takes them out of theirs. Nothing else about them
	/// changes, which is why a reconciled one may be among them. A budget that keeps books
	/// records each one, as for any edit.
	async fn put(
		&mut self,
		k: Book,
		payments: &[Payment],
		envelope: Option<Env>,
		filing: Option<&str>,
	) -> Result<()> {
		let books = self.book(k)?.accounting_mode == "ledger";
		let mut changed = HashSet::new();
		for chunk in payments.chunks(CHUNK) {
			let ids = chunk.iter().map(|p| p.id).collect::<Vec<_>>();
			if books {
				let mut lines: HashMap<Tid, Vec<TransactionLine>> = HashMap::new();
				for line in TransactionLine::query()
					.filter(|l| l.transaction_id.in_list(ids.clone()))
					.all(&self.tx)
					.await?
				{
					lines.entry(line.transaction_id).or_default().push(line);
				}
				let events = Transaction::query()
					.filter(|t| t.id.in_list(ids.clone()))
					.all(&self.tx)
					.await?
					.iter()
					.map(|t| {
						let before = lines.remove(&t.id).unwrap_or_default();
						self.event(t, &before, k, "transactionEdited").into_row()
					})
					.collect();
				openbudget_db::insert_many_fast(&self.tx, events).await?;
				let mut q = Page::new(self.tx.dialect());
				let marks = ids
					.iter()
					.map(|id| q.arg(Sql::Uuid(id.uuid())))
					.collect::<Vec<_>>();
				self.tx
					.execute(Statement {
						sql: format!(
							"UPDATE \"transaction\" SET revision=revision+1 WHERE id IN ({})",
							marks.join(",")
						),
						args: q.args,
					})
					.await?;
			}
			let lines = chunk
				.iter()
				.map(|p| Id::<TransactionLine>::from_uuid(p.line))
				.collect::<Vec<_>>();
			TransactionLine::update()
				.filter(|l| l.id.in_list(lines))
				.set(|l| l.envelope_id, envelope)
				.set(|l| l.filing, filing.map(str::to_owned))
				.run(&self.tx)
				.await?;
			changed.extend(
				chunk
					.iter()
					.map(|p| Change(k, Some(p.account), Some(month_key_of(p.date)))),
			);
		}
		self.changes.extend(changed);
		Ok(())
	}

	pub(super) async fn sorting(&mut self, m: &str, v: &Value) -> Result<Value> {
		let k = id(v, "entityId")?;
		match m {
			"list" => return self.unsorted(k, v).await,
			"count" => return self.waiting(k).await,
			"sorted" => return self.sorted(k, v).await,
			_ => {}
		}
		if self.book(k)?.archived_at.is_some() {
			return Err(invalid("An archived budget rejects changes"));
		}
		let as_of = string(v, "asOf")
			.map(|raw| parse_timestamp(&raw))
			.transpose()?;
		match m {
			"file" => self.file(k, v, as_of).await,
			"undo" => self.undo(k, v).await,
			"restore" => self.restore(k, &v["undo"]).await,
			_ => {
				let known = self.known(k, as_of).await?;
				let mut filed = 0;
				let mut moves = Vec::with_capacity(known.len());
				for ((envelope, filing), payments) in known {
					let to = Spot::new(Some(envelope), Some(filing));
					moves.extend(self.shift(k, &payments, &to).await?);
					filed += payments.len();
				}
				Ok(json!({"filedCount": filed, "undo": {"moves": moves}}))
			}
		}
	}

	/// Refuses an envelope that is not this budget's, without saying whether
	/// it is another's.
	async fn own_envelope(&self, k: Book, envelope: Env) -> Result<()> {
		self.ensure_envelope(k, envelope)
			.await
			.map_err(|err| match err.status.is_server_error() {
				true => err,
				false => missing("Envelope"),
			})
	}

	/// Files the payments to one payee, or some of them, where the person
	/// says, and with `remember` makes that the payee's rule. An app leaves
	/// what the person took back: that waits for them.
	async fn file(&mut self, k: Book, v: &Value, as_of: Option<Day>) -> Result<Value> {
		let envelope: Env = id(v, "envelopeId")?;
		self.own_envelope(k, envelope).await?;
		let whom = Whom::named(self, k, v)
			.await?
			.ok_or_else(|| invalid("payeeId or description is required"))?;
		let chosen = chosen(v)?;
		if whom == Whom::Called(String::new()) && chosen.is_none() {
			return Err(invalid(
				"Payments with no payee and no description are filed by their ids",
			));
		}
		let remember = v["remember"] == true;
		let mut rule = Value::Null;
		if remember {
			let Whom::Payee(payee) = &whom else {
				return Err(invalid("Only a payee can be remembered"));
			};
			let was = self.for_payee(k, *payee).await?;
			rule = json!({
				"payeeId": payee,
				"envelopeId": envelope,
				"was": was.map(|r| json!({"envelopeId": r.envelope_id, "enabled": r.enabled})),
			});
			let kept = json!({"entityId": k, "payeeId": payee, "envelopeId": envelope});
			self.parties("transactionRule", "upsert", &kept).await?;
		}
		let mut payments = self
			.payments(k, Which::Unsorted, Some(&whom), as_of)
			.await?;
		if let Some(chosen) = &chosen {
			payments.retain(|p| chosen.contains(&p.id));
		}
		let asked = chosen.map_or(payments.len(), |chosen| chosen.len());
		let locked = payments.iter().filter(|p| p.held == Held::Locked).count();
		payments.retain(|p| p.held == Held::No && !(self.by_app && p.taken_back()));
		let to = Spot::new(Some(envelope), self.by_app.then_some(BY_APP));
		let moves = self.shift(k, &payments, &to).await?;
		Ok(json!({
			"filedCount": payments.len(),
			"lockedCount": locked,
			"skippedCount": asked - payments.len() - locked,
			"remembered": remember,
			"undo": {"moves": moves, "rule": rule},
		}))
	}

	/// Puts `payments` in `to`, and says what moved from where, which is what
	/// [`Self::restore`] needs to put it all back.
	async fn shift(&mut self, k: Book, payments: &[Payment], to: &Spot) -> Result<Vec<Value>> {
		self.put(
			k,
			payments,
			to.envelope.map(Env::from_uuid),
			to.filing.as_deref(),
		)
		.await?;
		let mut from: std::collections::BTreeMap<&Spot, Vec<Tid>> = Default::default();
		for payment in payments {
			from.entry(&payment.spot).or_default().push(payment.id);
		}
		Ok(from
			.into_iter()
			.map(|(was, ids)| json!({"was": was.write(), "now": to.write(), "transactionIds": ids}))
			.collect())
	}

	/// Puts back what one filing or one undo changed, given the `undo` it
	/// answered with, as if it had not happened: every payment to the spot it
	/// was in, and the payee's rule as it was. What has changed since stays.
	async fn restore(&mut self, k: Book, undo: &Value) -> Result<Value> {
		let moves = undo["moves"]
			.as_array()
			.ok_or_else(|| invalid("undo is required"))?;
		let (mut asked, mut restored) = (0, 0);
		for step in moves {
			let was = Spot::read(&step["was"], false)?;
			let now = Spot::read(&step["now"], true)?;
			let ids = ids(step)?.into_iter().collect::<HashSet<_>>();
			if let Some(envelope) = was.envelope {
				self.own_envelope(k, Env::from_uuid(envelope)).await?;
			}
			let mut payments = self.payments(k, Which::At(&now), None, None).await?;
			payments.retain(|p| p.held == Held::No && ids.contains(&p.id));
			self.shift(k, &payments, &was).await?;
			asked += ids.len();
			restored += payments.len();
		}
		let mut rule_restored = false;
		if !undo["rule"].is_null() {
			let payee: Pid = id(&undo["rule"], "payeeId")?;
			let made: Env = id(&undo["rule"], "envelopeId")?;
			let rule = self.for_payee(k, payee).await?;
			if let Some(mut rule) = rule.filter(|r| r.envelope_id == made && r.enabled) {
				let was = &undo["rule"]["was"];
				if was.is_null() {
					rule.destroy(&self.tx).await?;
				} else {
					let envelope: Env = id(was, "envelopeId")?;
					self.own_envelope(k, envelope).await?;
					rule.envelope_id = envelope;
					rule.enabled = was["enabled"] == true;
					rule.save(&self.tx).await?;
				}
				rule_restored = true;
			}
		}
		Ok(json!({
			"restoredCount": restored,
			"keptCount": asked - restored,
			"ruleRestored": rule_restored,
		}))
	}

	/// Takes payments that were filed for the person out of their envelope:
	/// the ones named, one payee's, those in one envelope or with one mark, or
	/// all of them. One the person has edited since is theirs and stays.
	async fn undo(&mut self, k: Book, v: &Value) -> Result<Value> {
		let whom = Whom::named(self, k, v).await?;
		let mut payments = self
			.payments(k, Which::Automatic, whom.as_ref(), None)
			.await?;
		if let Some(chosen) = chosen(v)? {
			payments.retain(|p| chosen.contains(&p.id));
		}
		if let Some(envelope) = optional::<Envelope>(v, "envelopeId")? {
			payments.retain(|p| p.spot.envelope == Some(envelope.uuid()));
		}
		if let Some(filing) = string(v, "filing") {
			payments.retain(|p| p.spot.filing.as_ref() == Some(&filing));
		}
		let locked = payments.iter().filter(|p| p.held != Held::No).count();
		payments.retain(|p| p.held == Held::No);
		let to = Spot::new(None, Some(TAKEN_BACK));
		let moves = self.shift(k, &payments, &to).await?;
		Ok(json!({
			"undoneCount": payments.len(),
			"lockedCount": locked,
			"undo": {"moves": moves},
		}))
	}

	/// How many payments wait for an envelope, and to how many payees, for
	/// the way in to the list. One read that sends no payment back.
	async fn waiting(&self, k: Book) -> Result<Value> {
		let mut q = Page::new(self.tx.dialect());
		let book = q.arg(Sql::Uuid(k.uuid()));
		q.sql = format!(
			"SELECT COUNT(*), CAST(COALESCE(SUM(g.n),0) AS BIGINT) FROM (SELECT COUNT(*) AS n \
			 {SPENDING} AND t.entity_id={book} AND {NO_TRANSFER} AND l.envelope_id IS NULL AND ({HELD})=0 \
			 GROUP BY t.payee_id, CASE WHEN t.payee_id IS NULL THEN t.description ELSE '' END) g"
		);
		let row = &self.ask(q).await?[0];
		Ok(json!({"groupCount": int(&row[0])?, "entryCount": int(&row[1])?}))
	}

	/// What was filed without asking or by a connected app, by payee,
	/// envelope and who filed it, the latest first.
	async fn sorted(&self, k: Book, v: &Value) -> Result<Value> {
		let limit = if v["limit"].is_null() {
			50
		} else {
			number(v, "limit")?
		};
		if !(1..=500).contains(&limit) {
			return Err(invalid("limit must be between 1 and 500"));
		}
		let mut q = Page::new(self.tx.dialect());
		let book = q.arg(Sql::Uuid(k.uuid()));
		q.sql = format!(
			"SELECT t.payee_id, CASE WHEN t.payee_id IS NULL THEN t.description ELSE '' END, \
			 l.envelope_id, l.filing, a.currency_code, MIN(p.name), MIN(e.name), COUNT(*), \
			 CAST(SUM(l.amount_minor) AS BIGINT), MAX({date}) \
			 FROM transaction_line l JOIN \"transaction\" t ON t.id=l.transaction_id \
			 JOIN account a ON a.id=t.account_id JOIN envelope e ON e.id=l.envelope_id \
			 LEFT JOIN payee p ON p.id=t.payee_id \
			 WHERE t.entity_id={book} AND {automatic} GROUP BY 1,2,3,4,5",
			date = self.date_text(),
			automatic = not_their_choice(),
		);
		#[derive(Default)]
		struct Pile {
			name: String,
			envelope: String,
			count: i64,
			last: NaiveDate,
			totals: Vec<(String, i64)>,
		}
		let mut piles: HashMap<(Whom, Env, String), Pile> = HashMap::new();
		let mut entries = 0;
		for row in self.ask(q).await? {
			let described = some_text(&row[1])?;
			let whom = Whom::new(key(&row[0])?, &described);
			let pile = piles
				.entry((whom, some_key(&row[2])?, some_text(&row[3])?))
				.or_default();
			pile.name = text(&row[5])?.unwrap_or(described);
			pile.envelope = some_text(&row[6])?;
			let count = int(&row[7])?;
			pile.count += count;
			entries += count;
			pile.totals.push((some_text(&row[4])?, int(&row[8])?));
			pile.last = pile.last.max(calendar(&row[9])?);
		}
		let group_count = piles.len();
		let mut piles = piles.into_iter().collect::<Vec<_>>();
		piles.sort_by(|((a, x, m), p), ((b, y, n), q)| {
			(Reverse(p.last), &p.name, a, x.uuid(), m).cmp(&(
				Reverse(q.last),
				&q.name,
				b,
				y.uuid(),
				n,
			))
		});
		piles.truncate(limit as usize);
		let items = piles
			.into_iter()
			.map(|((whom, envelope, filing), mut pile)| {
				pile.totals.sort();
				let (payee, description) = match whom {
					Whom::Payee(pid) => (Some(pid), None),
					Whom::Called(description) => (None, Some(description)),
				};
				json!({
					"payeeId": payee,
					"description": description,
					"name": pile.name,
					"envelopeId": envelope,
					"envelopeName": pile.envelope,
					"filing": filing,
					"count": pile.count,
					"lastDate": pile.last,
					"totals": pile.totals.iter().map(|(currency, minor)| {
						json!({"currencyCode": currency, "amountMinor": minor})
					}).collect::<Vec<_>>(),
				})
			})
			.collect::<Vec<_>>();
		Ok(json!({"items": items, "groupCount": group_count, "entryCount": entries}))
	}

	/// The payments with no envelope in every account of `k`, by payee, the
	/// most first, or only those to the payee the request names.
	async fn unsorted(&self, k: Book, v: &Value) -> Result<Value> {
		let limit = if v["limit"].is_null() {
			50
		} else {
			number(v, "limit")?
		};
		if !(1..=100).contains(&limit) {
			return Err(invalid("limit must be between 1 and 100"));
		}
		let after = string(v, "cursor")
			.map(|raw| Place::read(&raw))
			.transpose()?;
		let as_of = Utc::now();
		let whom = Whom::named(self, k, v).await?;
		let payments = self
			.payments(k, Which::Unsorted, whom.as_ref(), None)
			.await?;
		let mut past = self.past(k, None).await?;
		let mut q = Page::new(self.tx.dialect());
		let book = q.arg(Sql::Uuid(k.uuid()));
		q.sql = format!(
			"SELECT e.id, e.name, CASE WHEN e.is_hidden OR c.is_hidden THEN 1 ELSE 0 END \
			 FROM envelope e JOIN category c ON c.id=e.category_id WHERE e.entity_id={book}"
		);
		let mut envelopes: HashMap<Env, String> = HashMap::new();
		let mut hidden = HashSet::new();
		for row in self.ask(q).await? {
			let envelope = some_key(&row[0])?;
			envelopes.insert(envelope, some_text(&row[1])?);
			if int(&row[2])? == 1 {
				hidden.insert(envelope);
			}
		}
		let mut q = Page::new(self.tx.dialect());
		let book = q.arg(Sql::Uuid(k.uuid()));
		q.sql = format!("SELECT p.id, p.name FROM payee p WHERE p.entity_id={book}");
		let mut payees: HashMap<Pid, String> = HashMap::new();
		for row in self.ask(q).await? {
			payees.insert(some_key(&row[0])?, some_text(&row[1])?);
		}
		let hints = self.hints(k, &past, &payees, &envelopes, &hidden).await?;
		let mut q = Page::new(self.tx.dialect());
		let book = q.arg(Sql::Uuid(k.uuid()));
		q.sql = format!(
			"SELECT COUNT(DISTINCT t.id) FROM transaction_line l \
			 JOIN \"transaction\" t ON t.id=l.transaction_id WHERE t.entity_id={book} \
			 AND {}",
			not_their_choice()
		);
		let filed = int(&self.ask(q).await?[0][0])?;

		let (mut locked, mut other) = (0, 0);
		let mut groups: HashMap<Whom, Group> = HashMap::new();
		for payment in payments {
			match payment.held {
				Held::Other => other += 1,
				Held::Locked => {
					locked += 1;
					if let Some(group) = groups.get_mut(&payment.whom) {
						group.locked += 1;
					} else {
						groups.insert(
							payment.whom,
							Group {
								locked: 1,
								..Group::default()
							},
						);
					}
				}
				Held::No => {
					let group = groups.entry(payment.whom.clone()).or_default();
					group.payments.push(payment);
				}
			}
		}
		groups.retain(|_, group| !group.payments.is_empty());
		let group_count = groups.len();
		let entry_count = groups.values().map(|g| g.payments.len()).sum::<usize>();
		let mut known = 0;
		let mut placed = Vec::with_capacity(group_count);
		for (whom, group) in groups {
			let past = past.remove(&whom).unwrap_or_else(|| stranger(&whom));
			let ready = group
				.payments
				.iter()
				.filter(|p| unasked(p, &past).is_some())
				.count();
			known += ready;
			placed.push((Place::of(&whom, &group), whom, group, past, ready));
		}
		placed.sort_by(|a, b| a.0.cmp(&b.0));
		if let Some(after) = after {
			placed.retain(|(place, ..)| *place > after);
		}
		let more = placed.len() > limit as usize;
		placed.truncate(limit as usize);
		let next = placed
			.last()
			.filter(|_| more)
			.map(|(place, ..)| place.write());

		let mut items = Vec::with_capacity(placed.len());
		for (_, whom, group, mut past, ready) in placed {
			let name = match &whom {
				Whom::Payee(pid) => payees.get(pid).cloned().unwrap_or_default(),
				Whom::Called(description) => description.clone(),
			};
			past.similar = hints.similar(&name);
			let bank_category = group.payments.iter().find_map(|p| p.bank_category.clone());
			past.bank = bank_category.as_deref().and_then(|c| hints.bank(c));
			let rule = past.rule.as_ref().map(|rule| {
				json!({
					"envelopeName": rule.envelope.and_then(|envelope| envelopes.get(&envelope)),
					"envelopeId": rule.envelope,
				})
			});
			let suggestion = match sorting::decide(&past) {
				Decision::File { envelope, why, .. } => Some((envelope, why, true)),
				Decision::Suggest { envelope, why } => Some((envelope, why, false)),
				Decision::Unsure => None,
			}
			.map(|(envelope, why, sure)| {
				json!({
					"envelopeId": envelope,
					"envelopeName": envelopes.get(&envelope),
					"why": match why {
						Why::Rule => "rule",
						Why::RuleOff => "ruleOff",
						Why::Filed { .. } => "history",
						Why::Similar { .. } => "similar",
						Why::Bank { .. } => "bank",
					},
					"reason": reason(&why),
					"sure": sure,
					"steady": match &why {
						Why::Rule => true,
						Why::Filed { times, of } => times == of,
						Why::RuleOff | Why::Similar { .. } | Why::Bank { .. } => false,
					},
				})
			});
			items.push(json!({
				"payeeId": match &whom {
					Whom::Payee(pid) => Some(*pid),
					Whom::Called(_) => None,
				},
				"description": match &whom {
					Whom::Payee(_) => None,
					Whom::Called(description) => Some(description),
				},
				"name": name,
				"count": group.payments.len(),
				"historyCount": group.payments.iter().filter(|p| p.history).count(),
				"lockedCount": group.locked,
				"takenBackCount": group.payments.iter().filter(|p| p.taken_back()).count(),
				"readyCount": ready,
				"firstDate": group.payments.last().map(|p| p.date),
				"lastDate": group.payments.first().map(|p| p.date),
				"totals": totals(&group.payments)?,
				"bankCategory": bank_category,
				"rule": rule,
				"suggestion": suggestion,
				"samples": group.payments.iter().take(SAMPLES).map(|p| json!({
					"transactionId": p.id,
					"date": p.date,
					"amountMinor": p.amount,
					"currencyCode": p.currency,
					"accountName": p.account_name,
					"description": p.description,
					"history": p.history,
				})).collect::<Vec<_>>(),
			}));
		}
		Ok(json!({
			"items": items,
			"nextCursor": next,
			"groupCount": group_count,
			"entryCount": entry_count,
			"readyCount": known,
			"lockedCount": locked,
			"otherCount": other,
			"filedCount": filed,
			"asOf": as_of.to_rfc3339(),
		}))
	}

	async fn hints<'a>(
		&self,
		k: Book,
		past: &HashMap<Whom, Past<Env>>,
		payees: &'a HashMap<Pid, String>,
		envelopes: &HashMap<Env, String>,
		hidden: &HashSet<Env>,
	) -> Result<Hints<'a>> {
		let mut names: HashMap<String, Vec<_>> = HashMap::new();
		for (whom, past) in past {
			let Whom::Payee(pid) = whom else { continue };
			let (envelope, times) = match sorting::decide(&Past {
				similar: None,
				bank: None,
				..past.clone()
			}) {
				Decision::File {
					envelope,
					why: Why::Rule,
					..
				} => (envelope, u32::MAX),
				Decision::File {
					envelope,
					why: Why::Filed { times, .. },
					..
				} => (envelope, times),
				Decision::Suggest {
					envelope,
					why: Why::Filed { times, of },
				} if sorting::mostly(times, of) => (envelope, times),
				_ => continue,
			};
			let Some(name) = payees.get(pid) else {
				continue;
			};
			let words = sorting::stem(name);
			if let Some(first) = words.first() {
				names.entry(first.clone()).or_default().push((
					words,
					name.as_str(),
					envelope,
					times,
				));
			}
		}
		let mut q = Page::new(self.tx.dialect());
		let book = q.arg(Sql::Uuid(k.uuid()));
		q.sql = format!(
			"SELECT b.category, l.envelope_id, COUNT(*) FROM bank_entry b \
			 JOIN transaction_line l ON l.transaction_id=b.transaction_id \
			 WHERE b.entity_id={book} AND b.category IS NOT NULL AND l.amount_minor<0 \
			 AND l.envelope_id IS NOT NULL AND l.filing IS NULL GROUP BY 1,2"
		);
		let mut used: HashMap<String, Vec<(u32, Env)>> = HashMap::new();
		for row in self.ask(q).await? {
			used.entry(some_text(&row[0])?)
				.or_default()
				.push((count(&row[2])?, some_key(&row[1])?));
		}
		let categories = used
			.into_iter()
			.filter_map(|(category, uses)| {
				let of = uses.iter().map(|(times, _)| times).sum();
				let (times, envelope) = uses.into_iter().max_by_key(|(times, _)| *times)?;
				(times >= 3 && sorting::mostly(times, of) && !hidden.contains(&envelope))
					.then_some((category, envelope))
			})
			.collect();
		Ok(Hints {
			names,
			categories,
			envelopes: envelopes
				.iter()
				.filter(|(envelope, _)| !hidden.contains(envelope))
				.map(|(envelope, name)| (sorting::stem(name), *envelope))
				.filter(|(words, _)| !words.is_empty())
				.collect(),
		})
	}
}

/// Where `payment` goes without asking, given its payee's `past`.
fn unasked(payment: &Payment, past: &Past<Env>) -> Option<(Env, &'static str)> {
	(payment.held == Held::No && !payment.taken_back())
		.then(|| files(past, payment.base))
		.flatten()
}

/// The transactions a request names, when it names any.
fn chosen(v: &Value) -> Result<Option<HashSet<Tid>>> {
	if v["transactionIds"].is_null() {
		return Ok(None);
	}
	Ok(Some(bulk_ids(v)?.into_iter().collect()))
}

/// The transactions one step of an undo names. There can be as many as one
/// press filed, so the cap on a bulk change does not hold here.
fn ids(v: &Value) -> Result<Vec<Tid>> {
	v["transactionIds"]
		.as_array()
		.ok_or_else(|| invalid("transactionIds required"))?
		.iter()
		.map(|id| parse_id(id.as_str().unwrap_or_default(), "transactionId"))
		.collect()
}

/// What the payments come to in each account currency. Currencies are never
/// added together.
fn totals(payments: &[Payment]) -> Result<Vec<Value>> {
	let mut sums: std::collections::BTreeMap<&str, i128> = std::collections::BTreeMap::new();
	for payment in payments {
		*sums.entry(&payment.currency).or_default() += i128::from(payment.amount);
	}
	sums.into_iter()
		.map(|(currency, sum)| {
			Ok(json!({"currencyCode": currency, "amountMinor": safe(sum, "A total")?}))
		})
		.collect()
}

/// A group's place in the list: the most payments first, then the latest. It
/// is also the cursor, so filing one group moves no other out of reach.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Place(Reverse<usize>, Reverse<NaiveDate>, String);

impl Place {
	fn of(whom: &Whom, group: &Group) -> Self {
		Self(
			Reverse(group.payments.len()),
			Reverse(group.payments.first().map_or(NaiveDate::MIN, |p| p.date)),
			match whom {
				Whom::Payee(pid) => format!("p{pid}"),
				Whom::Called(description) => format!("d{description}"),
			},
		)
	}
	fn write(&self) -> String {
		URL_SAFE_NO_PAD.encode(format!("{}|{}|{}", self.0.0, self.1.0, self.2))
	}
	fn read(raw: &str) -> Result<Self> {
		let place = || {
			let text = String::from_utf8(URL_SAFE_NO_PAD.decode(raw).ok()?).ok()?;
			let mut parts = text.splitn(3, '|');
			Some(Self(
				Reverse(parts.next()?.parse().ok()?),
				Reverse(parts.next()?.parse().ok()?),
				parts.next()?.to_owned(),
			))
		};
		place().ok_or_else(|| invalid("Invalid cursor"))
	}
}
