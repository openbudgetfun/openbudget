//! What comes with time: bills and fines coming up, envelopes that went
//! over, transactions to sort, bank connections that stopped, and the weekly
//! review.
//!
//! It runs hourly and only decides. [`super::record`] sees to it that a
//! person is told once, so a run that is repeated, late or in two places
//! says nothing twice.
//!
//! # Time
//!
//! OpenBudget keeps a time zone for each budget and none for a person. What
//! is about a budget goes by that budget's zone. What a person gets once
//! whatever budgets they have, sorting and the weekly review, goes by the
//! zone of their [`home`] budget. Nothing is told outside [`AWAKE`]; it
//! waits for the morning, and is told then if it still holds.
//!
//! # What is old says nothing
//!
//! An imported year says at most one thing, that there is something to sort,
//! and only when some of it is from the last [`RECENT_DAYS`] days. Bills and
//! deadlines in the past are not looked for, one entered today is not told
//! about today, and envelopes that were over at the first look of a month
//! are left alone.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;
use std::ops::Range;

use chrono::Datelike;
use chrono::Duration;
use chrono::NaiveDate;
use chrono::Weekday;
use openbudget_api::BankLinkHealth as Health;
use openbudget_api::NotificationKind as Kind;
use openbudget_api::NotificationTopic as Topic;
use openbudget_core::budgeting::month_key_of;
use openbudget_db::Entity;
use openbudget_db::EntityMember;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::Json;
use openbudget_db::MonzoConnection;
use openbudget_db::NewOverBudgetLook;
use openbudget_db::Notice;
use openbudget_db::Notification;
use openbudget_db::NotificationChoice;
use openbudget_db::OverBudgetLook;
use openbudget_db::PlaidConnection;
use openbudget_db::Read;
use openbudget_db::RecurringTransaction;
use openbudget_db::SimplefinConnection;
use openbudget_db::Timestamp;
use uuid::Uuid;

use super::Event;
use super::For;
use super::Result;
use super::User;
use super::deliver;
use super::record_for;
use super::tell;
use crate::api::budget;
use crate::api::codec::ApiError;
use crate::api::planning;
use crate::api::state::BackendState;
use crate::background::Now;
use crate::background::Outcome;
use crate::background::Report;

/// The hours, in local time, in which anything is told. Emails about
/// deadlines start at the same one.
const AWAKE: Range<i8> = 8..21;

/// When the weekly review is told: Sunday, late in the afternoon. A server
/// that was down for all of it says nothing that week.
const REVIEW: (Weekday, Range<i8>) = (Weekday::Sun, 17..20);

/// How recent a transaction has to be to be worth sorting now.
const RECENT_DAYS: i64 = 7;

/// How long a connection has to have failed. One is read again at least once
/// a day, so this is several tries.
const FAILING_DAYS: i64 = 3;

/// A connection that stopped longer ago than this is old news.
const STOPPED_DAYS: i64 = 30;

/// How long a row is kept. No event's key can come up again after so long.
const KEPT_DAYS: i64 = 90;

/// One look at everything, as of `now`. A part that fails, or one budget in
/// it, does not hold up the others: it is looked at again in an hour.
pub(crate) async fn run(state: &BackendState, now: Now) -> Outcome {
	let mut report = Report::default();
	let bills = bills(state, now, &mut report).await;
	part(&mut report, "bills", bills);
	let fines = fines(state, now, &mut report).await;
	part(&mut report, "fines", fines);
	let over = over(state, now, &mut report).await;
	part(&mut report, "envelopes", over);
	let sorting = sorting(state, now, &mut report).await;
	part(&mut report, "transactions", sorting);
	let banks = banks(state, now, &mut report).await;
	part(&mut report, "bank connections", banks);
	let reviews = reviews(state, now, &mut report).await;
	part(&mut report, "weekly reviews", reviews);
	let old = Notification::query()
		.filter(|n| n.created_at.lt(now - Duration::days(KEPT_DAYS)))
		.delete(&state.db)
		.await;
	part(&mut report, "old rows", old.map(drop).map_err(Into::into));
	Ok(report)
}

/// Counts and logs a part that could not be looked at.
fn part(report: &mut Report, name: &str, outcome: Result<()>) {
	if outcome.is_err() {
		eprintln!("background: notifications could not read {name}");
		report.failed += 1;
	}
}

/// Counts what came of telling someone.
fn count(report: &mut Report, told: Result<usize>) {
	match told {
		Ok(0) => report.skipped += 1,
		Ok(told) => report.done += told,
		Err(_) => report.failed += 1,
	}
}

/// The day in `entity`'s time zone, when it is an hour to tell anyone
/// anything. None too for a zone that is not known.
fn awake(entity: &Entity, now: Now) -> Option<NaiveDate> {
	planning::local(entity, now)
		.ok()
		.filter(|(_, hour)| AWAKE.contains(hour))
		.map(|(day, _)| day)
}

/// Whether something was entered on `today`: whoever entered it knows.
fn entered(entity: &Entity, created: Timestamp, today: NaiveDate) -> bool {
	planning::local(entity, created).is_ok_and(|(day, _)| day >= today)
}

/// Those of `ids` that are there and not archived.
async fn budgets(
	state: &BackendState,
	ids: impl Iterator<Item = Id<Entity>>,
) -> Result<HashMap<Id<Entity>, Entity>> {
	let ids: Vec<_> = ids.collect::<HashSet<_>>().into_iter().collect();
	let mut found = HashMap::with_capacity(ids.len());
	for some in ids.chunks(500) {
		let rows = Entity::query()
			.filter(|e| e.id.in_list(some.to_vec()) & e.archived_at.is_null())
			.all(&state.db)
			.await?;
		found.extend(rows.into_iter().map(|e| (e.id, e)));
	}
	Ok(found)
}

/// How many days ahead a bill is told of. One that comes every day is not
/// news.
fn notice_days(frequency: &str) -> Option<i64> {
	match frequency {
		"daily" => None,
		"weekly" | "biweekly" => Some(1),
		_ => Some(3),
	}
}

async fn bills(state: &BackendState, now: Now, report: &mut Report) -> Result<()> {
	let rows = RecurringTransaction::query()
		.filter(|r| {
			r.is_active.eq(true)
				& r.amount_minor.lt(0)
				& r.next_date.gte(now - Duration::days(2))
				& r.next_date.lte(now + Duration::days(5))
		})
		.order_by(|r| r.id.asc())
		.all(&state.db)
		.await?;
	let entities = budgets(state, rows.iter().map(|r| r.entity_id)).await?;
	// The first bill of each budget and day speaks for the others.
	let mut due = BTreeMap::new();
	for bill in rows {
		let Some(entity) = entities.get(&bill.entity_id) else {
			continue;
		};
		let Some(today) = awake(entity, now) else {
			continue;
		};
		let on = bill.next_date.date_naive();
		let soon = notice_days(&bill.frequency)
			.is_some_and(|days| (0..=days).contains(&(on - today).num_days()));
		if soon
			&& bill.end_date.is_none_or(|end| bill.next_date <= end)
			&& !entered(entity, bill.created_at, today)
		{
			due.entry((entity.id.uuid(), on)).or_insert(bill.id);
		}
	}
	for ((budget, on), bill) in due {
		let event = Event::BillDue { bill, on };
		count(
			report,
			tell(state, Id::from_uuid(budget), event, For::Everyone, now).await,
		);
	}
	Ok(())
}

/// On the days the owner's email goes too, for anyone who can open the
/// budget. The email keeps its own switch, on the notice, and its own record.
async fn fines(state: &BackendState, now: Now, report: &mut Report) -> Result<()> {
	let open = vec!["open".to_owned(), "challenged".to_owned()];
	let notices = Notice::query()
		.filter(|n| n.status.in_list(open))
		.all(&state.db)
		.await?;
	let entities = budgets(state, notices.iter().map(|n| n.entity_id)).await?;
	for notice in notices {
		let Some(entity) = entities.get(&notice.entity_id) else {
			continue;
		};
		let Some(day) = awake(entity, now) else {
			continue;
		};
		if planning::notice_deadline(&notice, day) && !entered(entity, notice.created_at, day) {
			let event = Event::FineDeadline {
				notice: notice.id,
				day,
			};
			count(
				report,
				tell(state, notice.entity_id, event, For::Everyone, now).await,
			);
		}
	}
	Ok(())
}

/// Envelopes that went over since the last look.
///
/// `over_budget_look` holds which were over then. What is over now and was
/// not went over in between, and only that is an event. The first look of a
/// month only takes note, so an envelope that starts the month over is never
/// told about until it has recovered.
///
/// An envelope that nobody put money in has no budget to go over. Several
/// that go over between two looks are one message, since they would read the
/// same. Going over again in the same month has the same key, so it is not
/// told again.
async fn over(state: &BackendState, now: Now, report: &mut Report) -> Result<()> {
	let looks: HashMap<Id<Entity>, OverBudgetLook> = OverBudgetLook::query()
		.all(&state.db)
		.await?
		.into_iter()
		.map(|look| (look.entity_id, look))
		.collect();
	let changes = budget::plan_changes(&state.db).await?;
	let entities = Entity::query()
		.filter(|e| e.archived_at.is_null())
		.all(&state.db)
		.await?;
	for entity in entities {
		let Ok((day, hour)) = planning::local(&entity, now) else {
			continue;
		};
		let month = month_key_of(day);
		let changed = changes.get(&entity.id).copied().unwrap_or(0);
		let last = looks.get(&entity.id).filter(|look| look.month == month);
		// A new month is noted at any hour, before anything happens in it.
		let look = last.is_none_or(|last| last.changes != changed && AWAKE.contains(&hour));
		if look {
			count(report, look_at(state, &entity, month, changed, now).await);
		}
	}
	Ok(())
}

async fn look_at(
	state: &BackendState,
	entity: &Entity,
	month: i32,
	changes: i64,
	now: Now,
) -> Result<usize> {
	// The Plan's own figures, in the budget's own currency.
	let plan = budget::month_for(state, entity, month).await?;
	let hidden: HashSet<&str> = plan
		.categories
		.iter()
		.filter(|category| category.is_hidden)
		.map(|category| category.id.as_str())
		.collect();
	let mut over = Vec::new();
	let mut had_money = HashSet::new();
	for row in &plan.envelopes {
		let shown = !row.envelope.is_hidden && !hidden.contains(row.envelope.category_id.as_str());
		if shown
			&& row.available_minor < 0
			&& let Ok(envelope) = row.envelope.id.parse::<Uuid>()
		{
			over.push(envelope);
			if row.carryover_minor + row.allocated_minor > 0 {
				had_money.insert(envelope);
			}
		}
	}
	let told = state
		.db
		.transaction(async |tx| {
			let Some(entity) = budget::held_entity(tx, entity.id).await? else {
				return Ok(vec![]);
			};
			let last = OverBudgetLook::query()
				.filter(|look| look.entity_id.eq(entity.id))
				.first(tx)
				.await?;
			let mut went = Vec::new();
			if let Some(mut last) = last {
				// Another server read newer figures in the meantime.
				if (last.month, last.changes) > (month, changes) {
					return Ok(vec![]);
				}
				if last.month == month {
					went = over
						.iter()
						.filter(|id| had_money.contains(*id) && !last.over.0.contains(id))
						.copied()
						.collect();
				}
				last.month = month;
				last.changes = changes;
				last.over = Json(over.clone());
				last.save(tx).await?;
			} else {
				NewOverBudgetLook {
					entity_id: entity.id,
					month,
					changes,
					over: Json(over.clone()),
				}
				.insert(tx)
				.await?;
			}
			for envelope in went {
				let event = Event::OverBudget {
					envelope: Id::<Envelope>::from_uuid(envelope),
					month,
				};
				let told = record_for(tx, &entity, event, For::Everyone, now).await?;
				// One that was told before must not hide one that was not.
				if !told.is_empty() {
					return Ok(told);
				}
			}
			Ok::<_, ApiError>(vec![])
		})
		.await?;
	deliver(state, &told).await;
	Ok(told.len())
}

/// The budget whose time zone stands for a person's own: the first of theirs
/// or, when they have none, the first shared with them.
async fn home(db: &impl Read, user: User) -> Result<Option<Entity>> {
	let own = Entity::query()
		.filter(|e| e.owner_id.eq(user) & e.archived_at.is_null())
		.all(db)
		.await?;
	let mut all = own;
	if all.is_empty() {
		let shared = EntityMember::query()
			.filter(|m| m.user_id.eq(user))
			.all(db)
			.await?
			.into_iter()
			.map(|m| m.entity_id)
			.collect::<Vec<_>>();
		if !shared.is_empty() {
			all = Entity::query()
				.filter(|e| e.id.in_list(shared) & e.archived_at.is_null())
				.all(db)
				.await?;
		}
	}
	Ok(all
		.into_iter()
		.min_by_key(|e| (e.sort_order, e.created_at, e.id.uuid())))
}

/// Transactions that arrived by themselves, from a bank or a schedule, since
/// the person was last told, and have no envelope.
async fn sorting(state: &BackendState, now: Now, report: &mut Report) -> Result<()> {
	let since = now - Duration::days(RECENT_DAYS);
	let arrived = budget::arrived_unsorted(&state.db, since).await?;
	let entities = budgets(state, arrived.keys().copied()).await?;
	let mut by_person: BTreeMap<Uuid, Vec<(&Entity, Timestamp)>> = BTreeMap::new();
	for entity in entities.values() {
		let event = Event::ToSort {
			day: now.date_naive(),
		};
		for person in budget::people_with(&state.db, entity, event.needs()).await? {
			by_person
				.entry(person.uuid())
				.or_default()
				.push((entity, arrived[&entity.id]));
		}
	}
	for (person, mut waiting) in by_person {
		let person = Id::from_uuid(person);
		let Some(home) = home(&state.db, person).await? else {
			continue;
		};
		let Some(day) = awake(&home, now) else {
			continue;
		};
		let last = Notification::query()
			.filter(|n| n.user_id.eq(person) & n.topic.eq(Topic::ToSort.as_str().to_owned()))
			.order_by(|n| n.created_at.desc())
			.first(&state.db)
			.await?
			.map(|n| n.created_at);
		waiting.sort_by_key(|(e, _)| (e.id != home.id, e.sort_order, e.id.uuid()));
		let new = waiting
			.iter()
			.find(|(_, arrived)| last.is_none_or(|last| *arrived > last));
		if let Some((entity, _)) = new {
			let event = Event::ToSort { day };
			count(
				report,
				tell(state, entity.id, event, For::One(person), now).await,
			);
		}
	}
	Ok(())
}

/// A bank connection that worked once and does not now. One that was never
/// finished has not stopped.
struct Stopped {
	budget: Id<Entity>,
	connection: Uuid,
	/// Who can connect it again, when only one person can.
	by: Option<User>,
	ended: bool,
	/// When it last worked.
	since: Timestamp,
	/// Since when it is known not to.
	failed: Timestamp,
}

async fn stopped(state: &BackendState) -> Result<Vec<Stopped>> {
	let mut all = Vec::new();
	let not_working = |health| matches!(health, Health::Failing | Health::Ended);
	for row in MonzoConnection::query().all(&state.db).await? {
		let health = crate::monzo::health(&row);
		if not_working(health)
			&& let Some(since) = row.last_synced_at
		{
			all.push(Stopped {
				budget: row.entity_id,
				connection: row.id.uuid(),
				by: Some(row.user_id),
				ended: health == Health::Ended,
				since,
				failed: since,
			});
		}
	}
	for row in SimplefinConnection::query().all(&state.db).await? {
		let health = crate::simplefin::connection::health(&row);
		if not_working(health)
			&& let Some(since) = row.last_synced_at
		{
			all.push(Stopped {
				budget: row.entity_id,
				connection: row.id.uuid(),
				by: Some(row.user_id),
				ended: health == Health::Ended,
				since,
				failed: since,
			});
		}
	}
	// Plaid is read only when someone asks, so a failure counts from the
	// last time they did rather than from the last time it worked.
	for row in PlaidConnection::query()
		.filter(|c| c.sync_status.eq("failed".to_owned()))
		.all(&state.db)
		.await?
	{
		if let Some(since) = row.last_synced_at {
			all.push(Stopped {
				budget: row.entity_id,
				connection: row.id.uuid(),
				by: None,
				ended: false,
				since,
				failed: row.updated_at,
			});
		}
	}
	Ok(all)
}

async fn banks(state: &BackendState, now: Now, report: &mut Report) -> Result<()> {
	let mut all = stopped(state).await?;
	all.retain(|stopped| {
		let silent = now - stopped.failed;
		silent <= Duration::days(STOPPED_DAYS)
			&& (stopped.ended || silent >= Duration::days(FAILING_DAYS))
	});
	let entities = budgets(state, all.iter().map(|s| s.budget)).await?;
	for stopped in all {
		let entity = entities.get(&stopped.budget);
		if entity.is_some_and(|entity| awake(entity, now).is_some()) {
			let event = Event::BankStopped {
				connection: stopped.connection,
				since: stopped.since,
			};
			let whom = stopped.by.map_or(For::Everyone, For::One);
			count(report, tell(state, stopped.budget, event, whom, now).await);
		}
	}
	Ok(())
}

async fn reviews(state: &BackendState, now: Now, report: &mut Report) -> Result<()> {
	let wanted = NotificationChoice::query()
		.filter(|c| c.kind.eq(Kind::WeeklyReview.as_str().to_owned()) & c.is_on.eq(true))
		.all(&state.db)
		.await?;
	for choice in wanted {
		let Some(home) = home(&state.db, choice.user_id).await? else {
			continue;
		};
		let Ok((day, hour)) = planning::local(&home, now) else {
			continue;
		};
		if day.weekday() == REVIEW.0 && REVIEW.1.contains(&hour) {
			let event = Event::WeeklyReview { day };
			count(
				report,
				tell(state, home.id, event, For::One(choice.user_id), now).await,
			);
		}
	}
	Ok(())
}
