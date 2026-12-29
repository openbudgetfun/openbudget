//! Month facts kept in memory between requests.
//!
//! Adding up a budget's history costs time in proportion to its length, and
//! the Plan, the home screen and the plan reports each need that sum. This
//! keeps the last sum of each budget and, on the next read, counts again
//! only the months written since (`openbudget_db::months`). The check runs
//! in the reader's own transaction, so the answer is exactly what adding up
//! everything in that snapshot gives, whichever server or job wrote.
//!
//! Only a transaction that has written nothing may read through here: what
//! it learns is kept for others.

use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::PoisonError;
use std::time::Duration;
use std::time::Instant;

use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Timestamp;
use openbudget_db::Tx;
use openbudget_db::Value;
use openbudget_db::months::EVERY_MONTH;
use openbudget_db::months::FACTS_KEPT;
use openbudget_db::months::SNAPSHOT;
use openbudget_db::months::changed_months;
use openbudget_db::months::sqlite_fact_counters;
use uuid::Uuid;

use super::Rows;
use super::Totals;
use super::undecodable;
use crate::api::codec::ApiError;

/// Most cells (an envelope's or a budget's month) kept at once, some 20
/// bytes each.
const MOST_CELLS: usize = 1_000_000;

/// Unchanged facts older than this are marked as read anew, so a budget
/// someone keeps opening never reaches [`FACTS_KEPT`].
const RENEW: Duration = Duration::from_secs(60 * 60);

/// With more changed months than this, the whole budget is added up again.
const MOST_MONTHS: usize = 24;

/// What the facts were read from: they are current while it stands, and
/// brought up to date from it when it does not.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Seen {
	/// The snapshot, and when the database server started: a server that
	/// took over from another numbers its transactions afresh.
	Postgres { snapshot: String, server: String },
	/// The budget's `register`, `accounts` and `plan` counters.
	Sqlite([i64; 3]),
}

/// Totals, and the snapshot they are the totals of.
#[derive(Clone)]
struct Facts {
	seen: Seen,
	/// A moment after the snapshot was taken. A transaction begun later has
	/// a later snapshot.
	known: Instant,
	totals: Arc<Totals>,
}

impl Facts {
	fn cells(&self) -> usize {
		let Totals {
			activity,
			history,
			allocations,
			flows,
		} = &*self.totals;
		let envelopes = activity
			.values()
			.chain(history.values())
			.chain(allocations.values());
		1 + flows.len() + envelopes.map(|months| 1 + months.len()).sum::<usize>()
	}
}

#[derive(Default)]
struct Shelf {
	budgets: HashMap<Uuid, (Facts, Instant)>,
	cells: usize,
}

impl Shelf {
	fn remove(&mut self, id: Uuid) {
		if let Some((facts, _)) = self.budgets.remove(&id) {
			self.cells -= facts.cells();
		}
	}
}

/// The facts of recently read budgets, shared by every request.
#[derive(Clone, Default)]
pub(in crate::api) struct KeptFacts(Arc<Mutex<Shelf>>);

impl KeptFacts {
	fn shelf(&self) -> MutexGuard<'_, Shelf> {
		self.0.lock().unwrap_or_else(PoisonError::into_inner)
	}

	/// Call before beginning the transaction the facts are read in.
	pub(in crate::api) fn reader(&self) -> Reader {
		Reader {
			kept: self.clone(),
			began: Instant::now(),
		}
	}

	pub(in crate::api) fn forget(&self, budgets: &[Id<Entity>]) {
		let mut shelf = self.shelf();
		for id in budgets {
			shelf.remove(id.uuid());
		}
	}

	fn find(&self, id: Uuid, began: Instant) -> Option<Facts> {
		let mut shelf = self.shelf();
		let (facts, used) = shelf.budgets.get_mut(&id)?;
		if facts.known > began || began.duration_since(facts.known) > FACTS_KEPT {
			return None;
		}
		*used = began;
		Some(facts.clone())
	}

	fn keep(&self, id: Uuid, facts: Facts) {
		let cells = facts.cells();
		let mut shelf = self.shelf();
		if cells > MOST_CELLS || shelf.budgets.get(&id).is_some_and(|(old, _)| old.known >= facts.known) {
			return;
		}
		shelf.remove(id);
		while shelf.cells + cells > MOST_CELLS {
			let Some(oldest) = shelf.budgets.iter().min_by_key(|(_, (_, used))| *used).map(|(id, _)| *id) else {
				break;
			};
			shelf.remove(oldest);
		}
		shelf.cells += cells;
		let used = facts.known;
		shelf.budgets.insert(id, (facts, used));
	}
}

/// Reads month facts for one transaction, begun after this was made.
pub(in crate::api) struct Reader {
	kept: KeptFacts,
	began: Instant,
}

impl Reader {
	/// The totals of `entities` in this transaction, for the months before
	/// `cutoff`, which begins one. They may hold later months too, which
	/// readers of [`Totals`] leave out.
	pub(in crate::api::budget) async fn read(
		&self,
		tx: &Tx,
		entities: &[Id<Entity>],
		cutoff: Timestamp,
	) -> Result<HashMap<Uuid, Arc<Totals>>, ApiError> {
		if entities.is_empty() {
			return Ok(HashMap::new());
		}
		match self.current(tx, entities).await {
			// A month past the cutoff may hold a total out of range, which
			// is no reason to refuse the months asked for.
			Err(error) if error.code == "ValidationException" => {
				Ok(super::totals(tx, Rows::Before(entities, cutoff)).await?.into_iter().map(|(id, totals)| (id, Arc::new(totals))).collect())
			}
			all => all,
		}
	}

	/// Every budget's facts as of the transaction's snapshot.
	async fn current(&self, tx: &Tx, entities: &[Id<Entity>]) -> Result<HashMap<Uuid, Arc<Totals>>, ApiError> {
		let ids: Vec<Uuid> = entities.iter().map(|id| id.uuid()).collect();
		let known: HashMap<Uuid, Facts> =
			ids.iter().filter_map(|id| Some((*id, self.kept.find(*id, self.began)?))).collect();
		let (seen, changed) = look(tx, &ids, &known).await?;
		let now = Instant::now();

		let mut out = HashMap::with_capacity(ids.len());
		let mut whole = Vec::new();
		let mut months = Vec::new();
		for id in ids {
			let facts = known.get(&id).cloned();
			match (facts, changed.get(&id)) {
				(Some(facts), None) => {
					out.insert(id, facts.totals.clone());
					if now.duration_since(facts.known) > RENEW {
						self.kept.keep(id, Facts { seen: seen[&id].clone(), known: now, ..facts });
					}
				}
				(Some(_), Some(set)) if set.len() <= MOST_MONTHS && !set.contains(&EVERY_MONTH) => {
					months.extend(set.iter().map(|m| (id, *m)));
				}
				_ => whole.push(id),
			}
		}
		if whole.is_empty() && months.is_empty() {
			return Ok(out);
		}

		let mut read = super::totals(tx, Rows::Of(&whole, &months)).await?;
		let partial: HashSet<Uuid> = months.iter().map(|(id, _)| *id).collect();
		for id in whole.into_iter().chain(partial) {
			let mut totals = read.remove(&id).unwrap_or_default();
			// Everything but the changed months stands.
			if let (Some(old), Some(set)) = (known.get(&id), changed.get(&id))
				&& months.iter().any(|(changed, _)| *changed == id)
			{
				let stands = |month: &i32| !set.contains(month);
				for (new, old) in [
					(&mut totals.activity, &old.totals.activity),
					(&mut totals.history, &old.totals.history),
					(&mut totals.allocations, &old.totals.allocations),
				] {
					for (envelope, months) in old {
						let mut months = months.iter().filter(|(m, _)| stands(m)).map(|(m, n)| (*m, *n)).peekable();
						if months.peek().is_some() {
							new.entry(*envelope).or_default().extend(months);
						}
					}
				}
				totals.flows.extend(old.totals.flows.iter().filter(|(m, _)| stands(m)).map(|(m, f)| (*m, *f)));
			}
			let totals = Arc::new(totals);
			out.insert(id, totals.clone());
			self.kept.keep(id, Facts { seen: seen[&id].clone(), known: now, totals });
		}
		Ok(out)
	}
}

/// What this transaction sees, by budget, and the months of the known
/// budgets that changed since they were read.
async fn look(
	tx: &Tx,
	ids: &[Uuid],
	known: &HashMap<Uuid, Facts>,
) -> Result<(HashMap<Uuid, Seen>, HashMap<Uuid, HashSet<i32>>), ApiError> {
	let mut changed: HashMap<Uuid, HashSet<i32>> = HashMap::new();
	if tx.dialect() == Dialect::Sqlite {
		let mut seen: HashMap<Uuid, Seen> = ids.iter().map(|id| (*id, Seen::Sqlite([0; 3]))).collect();
		for row in tx.fetch(sqlite_fact_counters(ids)).await? {
			let mut counters = [0; 3];
			for (counter, value) in counters.iter_mut().zip(&row[1..]) {
				let Value::Int(value) = value else {
					return Err(undecodable("counter", value));
				};
				*counter = *value;
			}
			seen.insert(super::uuid(&row[0])?, Seen::Sqlite(counters));
		}
		for (id, facts) in known {
			if facts.seen != seen[id] {
				changed.entry(*id).or_default().insert(EVERY_MONTH);
			}
		}
		return Ok((seen, changed));
	}

	let since: Vec<(Uuid, &str)> = known
		.iter()
		.filter_map(|(id, facts)| match &facts.seen {
			Seen::Postgres { snapshot, .. } => Some((*id, snapshot.as_str())),
			Seen::Sqlite(..) => None,
		})
		.collect();
	let snapshot = tx.fetch(Statement {
		sql: SNAPSHOT.to_owned(),
		args: vec![],
	});
	let changes = async {
		if since.is_empty() {
			Ok(Vec::new())
		} else {
			tx.fetch(changed_months(&since)).await
		}
	};
	let (snapshot, changes) = tokio::try_join!(snapshot, changes)?;
	let now = match snapshot.first().map(Vec::as_slice) {
		Some([Value::Text(snapshot), Value::Text(server)]) => Seen::Postgres {
			snapshot: snapshot.clone(),
			server: server.clone(),
		},
		_ => return Err(ApiError::internal("Budget fact snapshot did not decode")),
	};
	for row in changes {
		let Value::Int(month) = row[1] else {
			return Err(undecodable("month", &row[1]));
		};
		changed.entry(super::uuid(&row[0])?).or_default().insert(i32::try_from(month).unwrap_or(EVERY_MONTH));
	}
	for (id, facts) in known {
		if !matches!((&facts.seen, &now), (Seen::Postgres { server: a, .. }, Seen::Postgres { server: b, .. }) if a == b) {
			changed.entry(*id).or_default().insert(EVERY_MONTH);
		}
	}
	Ok((ids.iter().map(|id| (*id, now.clone())).collect(), changed))
}

#[cfg(test)]
pub(in crate::api::budget::household) mod tests;
