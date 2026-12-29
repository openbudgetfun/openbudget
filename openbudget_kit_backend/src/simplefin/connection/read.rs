//! Reading a connection: up to two years back the first time, and what is new
//! from then on.
//!
//! One request answers for every bank account at once, 90 days at a time, and
//! a day has only so many requests. [`Walk`](super::super::history::Walk)
//! decides what to ask for next. Each answer is saved before the next request,
//! so a read that is cut off or runs out of requests goes on from there,
//! whoever goes on with it.
//!
//! Banks fail on their own. What is wrong with one is kept beside the
//! connection for the person to see, and that bank is read back to where it
//! was last whole once it works again. The others go on.

use std::collections::HashMap;
use std::collections::HashSet;

use chrono::Duration;
use leptoskit_db::Update;
use openbudget_db::DbError;
use openbudget_db::Institution;

use super::super::accounts::Account;
use super::super::accounts::AccountKey;
use super::super::accounts::Contents;
use super::super::accounts::ProblemKind as Said;
use super::super::accounts::Snapshot;
use super::super::accounts::Transaction;
use super::super::history::MAX_WINDOW;
use super::super::history::Needs;
use super::super::history::OVERLAP;
use super::super::history::Step as Next;
use super::held::Held;
use super::held::Stop;
use super::*;
use crate::api::bank_feed::BankAccount;
use crate::api::bank_feed::Intake;
use crate::api::bank_feed::Link;
use crate::api::bank_feed::Movement;
use crate::api::bank_feed::SIMPLEFIN;
use crate::background::Job;
use crate::background::Now;
use crate::background::Outcome;
use crate::background::Report;

type Step<T> = std::result::Result<T, Stop>;

/// How often a connection is read. Banks give a provider new payments about
/// once a day.
const EVERY: Duration = Duration::hours(6);

/// How long one that failed is left alone.
const REST: Duration = Duration::hours(2);

/// How far apart reads that would be due together are spread.
const SPREAD: Duration = Duration::hours(1);

/// The longest name given to a bank account.
const LONGEST_NAME: usize = 100;

/// How a read went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Read {
	/// Everything the provider has now is saved.
	Done,
	/// Today's requests are spent. It goes on tomorrow.
	Waiting,
	/// Someone else is reading it, or it is gone.
	Busy,
	/// The provider no longer lets it in.
	Ended,
	/// The person's subscription with the provider is unpaid.
	Lapsed,
	/// It is tried again later.
	Failed,
}

/// Reads the connection `id` once.
///
/// # Errors
///
/// `ValidationException` for a reason the person can do something about,
/// such as an archived budget. Everything else is a [`Read`].
pub(super) async fn read(
	state: &BackendState,
	config: &Config,
	id: Id<SimplefinConnection>,
) -> Result<Read> {
	let mut held = match Held::take(&state.db, id).await {
		Ok(Some(held)) => held,
		Ok(None) => return Ok(Read::Busy),
		Err(_) => return Ok(Read::Failed),
	};
	let read = look(state, config, &mut held).await;
	let now = leptoskit_db::now();
	let resting = |row: Update<SimplefinConnection>| {
		row.set(|c| c.failing, true)
			.set(|c| c.next_at, Some(soon(now + REST)))
	};
	let (released, answer) = match read {
		Ok(Some(began)) => {
			let done = held.release(&state.db, |row| {
				afresh(row)
					.set(|c| c.status, LINKED.to_owned())
					.set(|c| c.last_synced_at, Some(began))
					// A read that took days is already due again.
					.set(|c| c.next_at, Some(soon(now.max(began + EVERY))))
			});
			(done.await, Read::Done)
		}
		Ok(None) => {
			let tomorrow = held::midnight(now) + Duration::days(1);
			let waits = held.release(&state.db, |row| {
				row.set(|c| c.next_at, Some(soon(tomorrow)))
			});
			(waits.await, Read::Waiting)
		}
		Err(Stop::Ended) => {
			let ends = held.release(&state.db, |row| {
				afresh(row)
					.set(|c| c.status, ENDED.to_owned())
					.set(|c| c.access_ciphertext, None::<String>)
					.set(|c| c.access_nonce, None::<String>)
					.set(|c| c.next_at, None::<Day>)
			});
			(ends.await, Read::Ended)
		}
		Err(Stop::Lapsed) => {
			let rests = held.release(&state.db, |row| {
				afresh(row)
					.set(|c| c.status, LAPSED.to_owned())
					.set(|c| c.next_at, Some(soon(now + Duration::days(1))))
			});
			(rests.await, Read::Lapsed)
		}
		Err(Stop::Lost) => return Ok(Read::Busy),
		Err(Stop::Left) => {
			leave::abandon(state, &held.row).await;
			return Ok(Read::Ended);
		}
		Err(Stop::Later) => (held.release(&state.db, resting).await, Read::Failed),
		Err(Stop::Refused(error)) => {
			let _ = held.release(&state.db, resting).await;
			return Err(error);
		}
	};
	Ok(if released.is_ok() {
		answer
	} else {
		Read::Failed
	})
}

/// The next read begins anew, and nothing went wrong with this one.
fn afresh(row: Update<SimplefinConnection>) -> Update<SimplefinConnection> {
	row.set(|c| c.walk_began_at, None::<Day>)
		.set(|c| c.walk_reached_at, None::<Day>)
		.set(|c| c.walk_empty, 0)
		.set(|c| c.failing, false)
}

/// A random moment in the hour from `at` on.
fn soon(at: Day) -> Day {
	let within = Uuid::new_v4().as_u128() % SPREAD.num_seconds().unsigned_abs() as u128;
	at + Duration::seconds(i64::try_from(within).unwrap_or(0))
}

/// Asks for everything the connection's bank accounts still need, and saves
/// it. Answers when that began, or none when the rest is for tomorrow.
async fn look(state: &BackendState, config: &Config, held: &mut Held) -> Step<Option<Day>> {
	// An archived budget, or a person who has left it, costs no request.
	drop(begin(state, held).await?);
	let access = held.access(config)?;
	let mut walk = held.walk(leptoskit_db::now());
	let mut banks = HashMap::new();
	loop {
		let (first, now) = (walk.reached().is_none(), leptoskit_db::now());
		let known = feeds(&state.db, held.row.id).await?;
		let window = match walk.next(
			needs(&known, &held.row.problems.0, first),
			held::made(&held.row, now),
		) {
			Next::Fetch(window) => window,
			Next::WaitForTomorrow => return Ok(None),
			Next::Done => break,
		};
		held.count(&state.db, now).await?;
		let answer = config.client.accounts(&access, window).await?;

		let mut troubles = if first {
			Vec::new()
		} else {
			held.row.problems.0.clone()
		};
		for account in &answer.accounts {
			// Only the first answer has the balance as it was when the walk
			// began, so an account that turns up later waits for the next.
			if !first
				&& !known
					.iter()
					.any(|feed| feed.external_id == key(&account.key))
			{
				continue;
			}
			let bank = bank_name(&answer, &account.key.connection_id);
			let institution = match banks.get(&account.key.connection_id) {
				Some(known) => *known,
				None => {
					let found = institution(state, bank).await;
					banks.insert(account.key.connection_id.clone(), found);
					found
				}
			};
			let refused = save(state, held, account, bank, institution, first).await?;
			troubles.extend(refused.map(|error| {
				let (kind, name) = (ProblemKind::Account, Some(title(bank, &account.name)));
				trouble(kind, Some(&account.key), name, error.message)
			}));
		}

		let known = feeds(&state.db, held.row.id).await?;
		troubles.extend(stated(&answer, &known));
		if first {
			troubles.extend(missing(&answer, &known, &troubles));
		}
		let mut told = HashSet::new();
		troubles.retain(|t| told.insert((t.kind.clone(), t.bank.clone(), t.account.clone())));

		let oldest = answer.oldest_posted(|account| {
			known
				.iter()
				.any(|feed| feed.read_to.is_none() && feed.external_id == key(account))
		});
		walk = walk.after(window, oldest, answer.is_complete());
		held.note(&state.db, walk, troubles).await?;
	}
	finish(state, held, walk.began()).await?;
	Ok(Some(walk.began()))
}

/// The budget, held for writing by the connection's reader. Whoever
/// connected it must still be able to edit the budget.
async fn begin(state: &BackendState, held: &Held) -> Step<Intake> {
	let intake = Intake::begin(state, held.row.user_id, held.row.entity_id).await?;
	intake.require_active()?;
	held.change(intake.tx(), |row| row).await?;
	Ok(intake)
}

/// What the bank accounts seen so far need from the walk. A bank that cannot
/// be read is not walked back for.
fn needs(feeds: &[BankFeed], troubles: &[SimplefinTrouble], first: bool) -> Needs {
	let readable = || {
		feeds
			.iter()
			.filter(|feed| first || !troubles.iter().any(|t| blocks(t, feed)))
	};
	Needs {
		history: readable().any(|feed| feed.read_to.is_none()),
		// Nothing is newer than a balance the bank has not updated since.
		kept_to: readable()
			.filter(|feed| first || feed.balance_at > feed.read_to)
			.filter_map(|feed| feed.read_to)
			.min(),
	}
}

/// Saves what an answer has of one account, by itself, so that what is wrong
/// with it stops no other. Answers why it could not be saved, if so.
async fn save(
	state: &BackendState,
	held: &Held,
	account: &Account,
	bank: &str,
	institution: Option<Id<Institution>>,
	first: bool,
) -> Step<Option<ApiError>> {
	let Contents::Money(statement) = &account.contents else {
		return Ok(None);
	};
	let link = Link {
		provider: SIMPLEFIN,
		connection: held.row.id.uuid(),
		// The provider makes new ids each time a person connects.
		lasting: false,
	};
	let seen = BankAccount {
		external_id: key(&account.key),
		name: title(bank, &account.name),
		kind: "",
		currency_code: statement.currency_code.into(),
		institution,
		balance: statement
			.balance
			.ok()
			.filter(|_| first)
			.map(|balance| (balance.minor, moment(balance.at).min(leptoskit_db::now()))),
		aside_minor: None,
	};
	let mut refused = None;
	for settling in [true, false] {
		let mut intake = begin(state, held).await?;
		let kept = keep(&mut intake, &link, &seen, &statement.transactions, settling);
		match kept.await {
			Ok(()) => {
				intake.finish(state).await?;
				return Ok(None);
			}
			// Such as when the person closed the account it updates. What the
			// bank said is kept.
			Err(error) if error.status.is_client_error() => refused = Some(error),
			Err(error) => return Err(error.into()),
		}
	}
	Ok(refused)
}

async fn keep(
	intake: &mut Intake,
	link: &Link,
	seen: &BankAccount,
	payments: &[Transaction],
	settling: bool,
) -> Result<()> {
	let (mut feed, _) = intake.bank_account(link, seen).await?;
	let movements = payments
		.iter()
		.map(|payment| {
			Ok(Movement {
				external_id: payment.id.clone(),
				date: intake.day(moment(payment.posted_at))?,
				amount_minor: payment.amount_minor,
				description: payment.description.clone(),
				merchant: payment.payee.clone(),
				category: None,
				pending: false,
				original: None,
			})
		})
		.collect::<Result<Vec<_>>>()?;
	intake.record(&feed, movements).await?;
	if settling {
		intake.settle(&mut feed).await?;
	}
	Ok(())
}

/// Notes, for each bank account nothing stood in the way of, that everything
/// it had when the walk `began` is saved, and brings its account up to date.
async fn finish(state: &BackendState, held: &Held, began: Day) -> Step<()> {
	let troubles = &held.row.problems.0;
	for seen in feeds(&state.db, held.row.id).await? {
		if troubles.iter().any(|t| blocks(t, &seen)) {
			continue;
		}
		let partial = troubles.iter().any(|t| is_about(t, &seen));
		for settling in [true, false] {
			let mut intake = begin(state, held).await?;
			let feed = BankFeed::query()
				.filter(|f| f.id.eq(seen.id))
				.first(intake.tx())
				.await?;
			let Some(mut feed) = feed else {
				break;
			};
			feed.read_to = if partial {
				// Asked for again next time, in case the rest turns up.
				feed.read_to.or(Some(began - (MAX_WINDOW - OVERLAP)))
			} else {
				// What posts after a balance that is days old is yet to come.
				let whole = feed.balance_at.map_or(began, |at| at.min(began));
				feed.read_to.max(Some(whole))
			};
			feed.save(intake.tx()).await?;
			intake.listed(&mut feed).await?;
			if settling {
				match intake.settle(&mut feed).await {
					Err(error) if error.status.is_client_error() => continue,
					settled => settled?,
				}
			}
			intake.finish(state).await?;
			break;
		}
	}
	Ok(())
}

/// A bank account's id within its connection. Two banks can both have an
/// account `1`.
fn key(key: &AccountKey) -> String {
	json!([key.connection_id, key.account_id]).to_string()
}

/// The moment something happened. A bank that knows only the day has it sent
/// as midnight in UTC, which is still the day before in America. Noon is that
/// day nearly everywhere.
pub(super) fn moment(at: Day) -> Day {
	if at == held::midnight(at) {
		at + Duration::hours(12)
	} else {
		at
	}
}

fn bank_name<'a>(answer: &'a Snapshot, connection: &str) -> &'a str {
	answer
		.connections
		.iter()
		.find(|bank| bank.id == connection)
		.map_or("", |bank| bank.institution.as_deref().unwrap_or(&bank.name))
}

/// The bank in the directory, for its logo.
async fn institution(state: &BackendState, bank: &str) -> Option<Id<Institution>> {
	crate::api::institutions::resolve_institution_id(&state.db, None, Some(bank))
		.await
		.ok()
		.flatten()
}

/// What to call a bank account: its own name, after its bank's unless that is
/// already in it.
pub(super) fn title(bank: &str, account: &str) -> String {
	let name = if account.is_empty() {
		bank.to_owned()
	} else if account.to_lowercase().contains(&bank.to_lowercase()) {
		account.to_owned()
	} else {
		format!("{bank} {account}")
	};
	if name.is_empty() {
		return "Bank account".into();
	}
	name.chars().take(LONGEST_NAME).collect()
}

fn trouble(
	kind: ProblemKind,
	about: Option<&AccountKey>,
	name: Option<String>,
	message: impl Into<String>,
) -> SimplefinTrouble {
	SimplefinTrouble {
		kind: json!(kind).as_str().unwrap_or_default().to_owned(),
		bank: about.map(|key| key.connection_id.clone()),
		account: about.map(|key| key.account_id.clone()),
		name,
		message: message.into(),
	}
}

/// Whether `trouble` is about `feed`, or about the bank it is at.
pub(super) fn is_about(trouble: &SimplefinTrouble, feed: &BankFeed) -> bool {
	let Ok((bank, account)) = serde_json::from_str::<(String, String)>(&feed.external_id) else {
		return false;
	};
	(trouble.bank.is_some() || trouble.account.is_some())
		&& trouble.bank.as_ref().is_none_or(|id| *id == bank)
		&& trouble.account.as_ref().is_none_or(|id| *id == account)
}

/// Whether `trouble` means that what was read of `feed` cannot be all there
/// was. An account with a payment missing is not held up for it.
fn blocks(trouble: &SimplefinTrouble, feed: &BankFeed) -> bool {
	json!(ProblemKind::Incomplete) != json!(trouble.kind) && is_about(trouble, feed)
}

/// What the provider says is wrong, and what in its answer cannot be used.
fn stated(answer: &Snapshot, feeds: &[BankFeed]) -> Vec<SimplefinTrouble> {
	let mut found = Vec::new();
	for problem in &answer.problems {
		let mut said = SimplefinTrouble {
			bank: problem.connection_id.clone(),
			account: problem.account_id.clone(),
			..trouble(
				match problem.kind {
					Said::General | Said::Request | Said::SignIn => ProblemKind::Provider,
					Said::Connection => ProblemKind::Bank,
					Said::ConnectionSignIn => ProblemKind::SignIn,
					Said::Account | Said::AccountFailed => ProblemKind::Account,
					Said::AccountIncomplete => ProblemKind::Incomplete,
				},
				None,
				None,
				problem.message.clone(),
			)
		};
		let bank = bank_name(answer, said.bank.as_deref().unwrap_or_default());
		said.name = feeds
			.iter()
			.find(|feed| said.account.is_some() && is_about(&said, feed))
			.map(|feed| feed.name.clone())
			.or_else(|| (!bank.is_empty()).then(|| bank.to_owned()));
		found.push(said);
	}
	for account in &answer.accounts {
		let bank = bank_name(answer, &account.key.connection_id);
		let mut add = |kind, message: &str| {
			let name = Some(title(bank, &account.name));
			found.push(trouble(kind, Some(&account.key), name, message));
		};
		match &account.contents {
			Contents::UnsupportedCurrency => {
				add(
					ProblemKind::Unsupported,
					"OpenBudget does not keep accounts in this currency.",
				)
			}
			Contents::Money(statement) if statement.balance.is_err() => {
				add(
					ProblemKind::Incomplete,
					"The balance of this account could not be read.",
				);
			}
			Contents::Money(statement) if !statement.rejected.is_empty() => {
				add(
					ProblemKind::Incomplete,
					"Some transactions of this account could not be read.",
				);
			}
			Contents::Money(_) => {}
		}
	}
	found
}

/// The bank accounts `answer` leaves out without a word in `troubles`.
fn missing(
	answer: &Snapshot,
	feeds: &[BankFeed],
	troubles: &[SimplefinTrouble],
) -> Vec<SimplefinTrouble> {
	let listed: HashSet<_> = answer.accounts.iter().map(|a| key(&a.key)).collect();
	feeds
		.iter()
		.filter(|feed| !listed.contains(&feed.external_id))
		.filter(|feed| !troubles.iter().any(|t| blocks(t, feed)))
		.filter_map(|feed| {
			let (connection_id, account_id) = serde_json::from_str(&feed.external_id).ok()?;
			let about = AccountKey {
				connection_id,
				account_id,
			};
			Some(trouble(
				ProblemKind::Missing,
				Some(&about),
				Some(feed.name.clone()),
				"The provider no longer lists this account.",
			))
		})
		.collect()
}

/// Reads each connection every six hours at a minute of its own, and lets go
/// of those whose person has left. That goes on when the settings are gone.
pub(crate) fn spawn_background(state: &BackendState) {
	if let Err(error @ SimplefinError::InvalidSetting) = Config::load(state) {
		eprintln!("SimpleFIN is off: {error}");
	}
	crate::background::start(
		state,
		Job::new(
			"simplefin-read",
			std::time::Duration::from_secs(60),
			std::time::Duration::from_secs(30 * 60),
			|state, now| {
				async move {
					let config = Config::load(&state).ok();
					upkeep(&state, config.as_ref(), now).await
				}
			},
		),
	);
}

pub(super) async fn upkeep(state: &BackendState, config: Option<&Config>, now: Now) -> Outcome {
	const DOWN: &str = "database unavailable";
	let mut report = Report::default();
	leave::sweep(state).await.map_err(|_| DOWN)?;
	// The server stopped while it claimed these, and nothing has the address.
	SimplefinConnection::query()
		.filter(|c| c.status.eq(CLAIMING.to_owned()) & c.lease_until.lt(Some(now)))
		.delete(&state.db)
		.await
		.map_err(|_| DOWN)?;
	let Some(config) = config else {
		return Ok(report);
	};
	for id in due(state, now).await.map_err(|_| DOWN)? {
		match read(state, config, id).await {
			Ok(Read::Done) => report.done += 1,
			Ok(Read::Failed) | Err(_) => {
				// The connection's own id, and nothing about the person.
				eprintln!("SimpleFIN connection {id} could not be read; it is tried again");
				report.failed += 1;
			}
			Ok(_) => report.skipped += 1,
		}
	}
	Ok(report)
}

/// The connections it is time to read, the longest overdue first.
async fn due(
	state: &BackendState,
	now: Now,
) -> std::result::Result<Vec<Id<SimplefinConnection>>, DbError> {
	let mut due = Vec::new();
	for row in SimplefinConnection::query()
		.filter(|c| c.next_at.lte(Some(now)))
		.order_by(|c| c.next_at.asc())
		.all(&state.db)
		.await?
	{
		let archived =
			Entity::query().filter(|e| e.id.eq(row.entity_id) & e.archived_at.is_not_null());
		if !archived.exists(&state.db).await? {
			due.push(row.id);
		}
	}
	Ok(due)
}
