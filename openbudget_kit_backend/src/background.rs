//! Work the server does on its own clock rather than for a request: exchange
//! rate refreshes, wallet refreshes, subscription collection, bank feed
//! upkeep, reminder emails and pruning.
//!
//! Only the application server calls [`spawn`]. Embedded backends and tests
//! never start timers, so they stay deterministic: tests call a job's run
//! function directly with the instant they want.
//!
//! Every periodic job goes through [`start`], which gives it the same
//! behaviour:
//!
//! - a name, an interval and a first run at a random point inside the first
//!   interval (at most five minutes in), so restarts and several instances do
//!   not all fire on the hour;
//! - a per-run time limit;
//! - a failure, a time-out or a panic is logged by the job's name and a
//!   short reason, never with personal data or a secret, and the job runs
//!   again at its next tick; other jobs never notice;
//! - on PostgreSQL, a run holds a transaction-scoped advisory lock named
//!   after the job, so two server instances sharing one database never run
//!   the same job at the same time. The second simply skips that tick.
//!   Jobs whose effects must happen once (reminder emails) also lock each
//!   row they act on, so the guarantee does not rest on this lock alone.

mod invoice_reminders;
mod notice_reminders;
mod prune;
#[cfg(test)]
mod tests;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use chrono::DateTime;
use chrono::Utc;
pub(crate) use invoice_reminders::run as invoice_reminders;
pub(crate) use notice_reminders::run as notice_reminders;
use openbudget_db::Dialect;
use openbudget_db::Read;
use openbudget_db::Statement;
pub(crate) use prune::run as prune_usage_holds;
use sha2::Digest;
use sha2::Sha256;

use crate::BackendState;

/// The instant a run acts for. Jobs read the time only from this, so tests
/// pick it.
pub(crate) type Now = DateTime<Utc>;

/// What one run did, for the log line. Counts only: never names, addresses
/// or amounts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Report {
	pub done: usize,
	pub skipped: usize,
	pub failed: usize,
}

/// A run's outcome: a report, or a short reason without personal data.
pub(crate) type Outcome = Result<Report, &'static str>;

type Run =
	Arc<dyn Fn(BackendState, Now) -> Pin<Box<dyn Future<Output = Outcome> + Send>> + Send + Sync>;

/// One periodic job.
#[derive(Clone)]
pub(crate) struct Job {
	pub name: &'static str,
	pub every: Duration,
	pub timeout: Duration,
	run: Run,
}

impl Job {
	pub(crate) fn new<F, Fut>(
		name: &'static str,
		every: Duration,
		timeout: Duration,
		run: F,
	) -> Self
	where
		F: Fn(BackendState, Now) -> Fut + Send + Sync + 'static,
		Fut: Future<Output = Outcome> + Send + 'static,
	{
		Self {
			name,
			every,
			timeout,
			run: Arc::new(move |state, now| Box::pin(run(state, now))),
		}
	}
}

/// What happened to one tick of a job.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Tick {
	Ran(Report),
	/// Another instance holds the job's lock.
	Busy,
	Failed(&'static str),
	TimedOut,
}

const HOUR: Duration = Duration::from_secs(60 * 60);
const MAX_JITTER: Duration = Duration::from_secs(5 * 60);

/// Starts every module's background work on the current Tokio runtime. A
/// job whose settings are missing starts nothing and says so once.
pub fn spawn(state: &BackendState) {
	// PARITY-SEAM: the exchange-rate refresh keeps its own hourly loop and
	// its one-second backfill queue in `api/budget/reports/provider.rs`,
	// which this workstream may not edit. Expose `provider::scheduled` as
	// `pub(crate)` and register it here with `start` to move it onto the
	// runner.
	crate::api::budget::reports::spawn_background(state);
	crate::billing::spawn_background(state);
	crate::plaid::spawn_background(state);
	crate::wallets::spawn_background(state);
	// The earlier server's hourly reminder sweeps. Both need a mail sender
	// that really delivers; without one they stay off.
	if state.auth_mailer.is_some() {
		start(
			state,
			Job::new(
				"notice-reminders",
				HOUR,
				Duration::from_secs(10 * 60),
				|s, now| async move { notice_reminders(&s, now).await },
			),
		);
		start(
			state,
			Job::new(
				"invoice-reminders",
				HOUR,
				Duration::from_secs(10 * 60),
				|s, now| async move { invoice_reminders(&s, now).await },
			),
		);
	} else {
		off("notice-reminders", "mail is not configured");
		off("invoice-reminders", "mail is not configured");
	}
	start(
		state,
		Job::new(
			"usage-hold-prune",
			HOUR,
			Duration::from_secs(5 * 60),
			|s, now| async move { prune_usage_holds(&s, now).await },
		),
	);
	// PARITY-SEAM: the earlier server posted due recurring transactions for
	// every budget hourly. The household workstream owns recurring rules in
	// `api/budget.rs`; once it exposes a `post_due(state, now)` function,
	// register it here as "recurring-post" with `start`.
	// PARITY-SEAM: the earlier server repaired cached balance drift daily at
	// 03:00 UTC. The register owns how a balance is derived per account kind
	// (`api/budget/register.rs` `apply_balances`, `reports::valuation_account`);
	// once it exposes a `verify_balances(state, now)` function, register it
	// here as "balance-verify".
}

/// Says once, at start-up, that a job is off and why.
pub(crate) fn off(name: &'static str, why: &'static str) {
	eprintln!("background: {name} is off: {why}");
}

/// Runs `job` every `job.every` from a random point in the first interval,
/// for as long as the runtime lives.
pub(crate) fn start(state: &BackendState, job: Job) {
	let state = state.clone();
	tokio::spawn(async move {
		tokio::time::sleep(jitter(job.every)).await;
		let mut ticks = tokio::time::interval(job.every);
		ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
		loop {
			ticks.tick().await;
			// A panic inside the run ends only this spawned task, not the loop.
			let (s, j) = (state.clone(), job.clone());
			let tick = tokio::spawn(async move { tick(&s, &j, Utc::now()).await })
				.await
				.unwrap_or(Tick::Failed("panicked"));
			log(job.name, &tick);
		}
	});
}

fn jitter(every: Duration) -> Duration {
	let span = every.min(MAX_JITTER).as_millis().max(1);
	let random = uuid::Uuid::new_v4().as_u128() % span;
	Duration::from_millis(u64::try_from(random).unwrap_or(0))
}

fn log(name: &str, tick: &Tick) {
	match tick {
		Tick::Ran(r) if r.done == 0 && r.failed == 0 => {}
		Tick::Ran(r) => {
			eprintln!(
				"background: {name} done={} skipped={} failed={}",
				r.done, r.skipped, r.failed
			)
		}
		Tick::Busy => {}
		Tick::Failed(why) => eprintln!("background: {name} failed: {why}"),
		Tick::TimedOut => eprintln!("background: {name} timed out"),
	}
}

/// One run of `job` at `now`, under its lock and time limit.
pub(crate) async fn tick(state: &BackendState, job: &Job, now: Now) -> Tick {
	let lock = match JobLock::acquire(state, job.name).await {
		Ok(Some(lock)) => lock,
		Ok(None) => return Tick::Busy,
		Err(why) => return Tick::Failed(why),
	};
	let outcome = tokio::time::timeout(job.timeout, (job.run)(state.clone(), now)).await;
	lock.release().await;
	match outcome {
		Ok(Ok(report)) => Tick::Ran(report),
		Ok(Err(why)) => Tick::Failed(why),
		Err(_) => Tick::TimedOut,
	}
}

/// The advisory lock key for a job: the first eight bytes of the SHA-256 of
/// its name, so the key is stable across builds and instances.
pub(crate) fn lock_key(name: &str) -> i64 {
	let digest = Sha256::digest(format!("openbudget.background.{name}").as_bytes());
	i64::from_be_bytes(digest[..8].try_into().expect("eight bytes"))
}

/// Held for one run. On PostgreSQL it is an open transaction holding
/// `pg_try_advisory_xact_lock`, released by ending the transaction, so a
/// crashed instance's lock goes with its connection. SQLite serves one
/// instance, and each job runs on one task, so it needs none.
pub(crate) struct JobLock(Option<openbudget_db::Tx>);

impl JobLock {
	pub(crate) async fn acquire(
		state: &BackendState,
		name: &str,
	) -> Result<Option<Self>, &'static str> {
		if state.db.dialect() != Dialect::Postgres {
			return Ok(Some(Self(None)));
		}
		let tx = state.db.begin().await.map_err(|_| "database unavailable")?;
		let rows = tx
			.fetch(Statement {
				sql: "SELECT pg_try_advisory_xact_lock($1)".into(),
				args: vec![openbudget_db::Value::Int(lock_key(name))],
			})
			.await
			.map_err(|_| "database unavailable")?;
		match rows.first().and_then(|row| row.first()) {
			Some(openbudget_db::Value::Bool(true)) => Ok(Some(Self(Some(tx)))),
			_ => Ok(None),
		}
	}

	pub(crate) async fn release(self) {
		if let Some(tx) = self.0 {
			let _ = tx.rollback().await;
		}
	}
}
