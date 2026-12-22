//! Answers kept on the device, so a screen someone returns to draws at once
//! instead of waiting for the network again.
//!
//! A kept answer is used only while the budget is being watched: the latest
//! counters from `entity/changes` must be the ones known when the answer was
//! asked for, and must have been confirmed moments ago. That is the same
//! freshness a screen left open has. Anything this client sends that could
//! change data forgets every answer, both when it leaves and when it ends, so
//! people always see their own writes.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::PoisonError;

use serde_json::Value;

use crate::BudgetChanges;

/// How long a check of the counters counts for. The app checks every five
/// seconds, so this forgives one slow reply.
const CONFIRMED_MS: i64 = 12_000;
/// An answer is asked for again after this long whatever the counters say,
/// for the few details that come from outside its budget.
const OLDEST_MS: i64 = 5 * 60_000;
/// Enough for the screens of a few budgets over several months.
const MOST_ANSWERS: usize = 64;

/// Milliseconds since the Unix epoch, or `None` while the host has no clock.
pub type Clock = fn() -> Option<i64>;

/// The reads worth keeping. The counters cover everything they show.
fn keeps(endpoint: &str, method: &str) -> bool {
	matches!(
		(endpoint, method),
		(
			"account"
				| "category" | "envelope"
				| "envelopeGoal"
				| "payee" | "recurringTransaction"
				| "transaction"
				| "transactionRule",
			"list"
		) | ("budget", "getMonth" | "open" | "listTemplates")
			| ("report", "spending" | "monthSummaries" | "ageOfMoney")
			| ("ledger", "listAccounts" | "listJournals" | "trialBalance")
	)
}

/// Whether a call can only read. Everything else is taken for a write.
fn only_reads(endpoint: &str, method: &str) -> bool {
	keeps(endpoint, method)
		|| method.starts_with("list")
		|| method.starts_with("get")
		|| matches!(
			(endpoint, method),
			("report" | "jwtRefresh", _)
				| ("entity", "changes")
				| ("privateAi", "status")
				| ("plaid", "configured")
				| ("invoice", "profile" | "contacts" | "expectedIncome")
				| ("recurringTransaction", "countDue")
				// Writing a widget, or saying what a button would do, keeps
				// nothing that a screen shows.
				| ("widget", "compose" | "previewEdit")
				| ("gallery", "check")
		)
}

/// One question: who asks, what, and with which arguments.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Question {
	token: String,
	endpoint: String,
	method: String,
	args: String,
}

/// A question on its way to the server, with what was known when it left.
pub(crate) struct Asked {
	question: Question,
	budget: String,
	writes: u64,
	counters: Option<BudgetChanges>,
	at: i64,
}

struct Answer {
	budget: String,
	counters: BudgetChanges,
	at: i64,
	value: Arc<Value>,
}

struct Confirmed {
	counters: BudgetChanges,
	at: i64,
}

#[derive(Default)]
struct Shelf {
	/// Moves with every write and every change of account.
	writes: u64,
	budgets: HashMap<String, Confirmed>,
	answers: HashMap<Question, Answer>,
}

/// What one client and its clones keep.
#[derive(Clone)]
pub(crate) struct KeptReads {
	clock: Clock,
	shelf: Arc<Mutex<Shelf>>,
}

/// Forgets every answer when the write it stands for ends, however it ends.
pub(crate) struct Writing(KeptReads);

impl Drop for Writing {
	fn drop(&mut self) {
		self.0.changed();
	}
}

impl KeptReads {
	pub(crate) fn new(clock: Clock) -> Self {
		Self {
			clock,
			shelf: Arc::default(),
		}
	}

	fn shelf(&self) -> MutexGuard<'_, Shelf> {
		self.shelf.lock().unwrap_or_else(PoisonError::into_inner)
	}

	fn changed(&self) {
		let mut shelf = self.shelf();
		shelf.writes += 1;
		shelf.answers.clear();
	}

	/// Forgets everything, counters included.
	pub(crate) fn forget(&self) {
		self.changed();
		self.shelf().budgets.clear();
	}

	/// Covers a call that may change data, for as long as it runs.
	pub(crate) fn writing(&self, endpoint: &str, method: &str) -> Option<Writing> {
		(!only_reads(endpoint, method)).then(|| {
			self.changed();
			Writing(self.clone())
		})
	}

	/// The kept answer, or the question to send. Neither for a call that is
	/// not kept.
	pub(crate) fn ask(
		&self,
		endpoint: &str,
		method: &str,
		args: &Value,
		token: Option<&str>,
	) -> Option<Result<Arc<Value>, Asked>> {
		if !keeps(endpoint, method) {
			return None;
		}
		let budget = args
			.get("entityId")
			.or_else(|| args.get("query")?.get("entityId"))?
			.as_str()?;
		let at = (self.clock)()?;
		let question = Question {
			token: token?.to_owned(),
			endpoint: endpoint.to_owned(),
			method: method.to_owned(),
			args: args.to_string(),
		};
		let mut shelf = self.shelf();
		let confirmed = shelf
			.budgets
			.get(budget)
			.filter(|confirmed| (0..=CONFIRMED_MS).contains(&(at - confirmed.at)))
			.map(|confirmed| confirmed.counters);
		if let Some(answer) = shelf.answers.get(&question) {
			if confirmed == Some(answer.counters) && (0..=OLDEST_MS).contains(&(at - answer.at)) {
				return Some(Ok(answer.value.clone()));
			}
			shelf.answers.remove(&question);
		}
		Some(Err(Asked {
			question,
			budget: budget.to_owned(),
			writes: shelf.writes,
			counters: confirmed,
			at,
		}))
	}

	/// Keeps an answer, unless something was written while it was on its way
	/// or the budget was not being watched when it was asked for.
	pub(crate) fn keep(&self, asked: Asked, value: Arc<Value>) {
		let mut shelf = self.shelf();
		let Some(counters) = asked.counters.filter(|_| shelf.writes == asked.writes) else {
			return;
		};
		if shelf.answers.len() >= MOST_ANSWERS {
			let oldest = shelf
				.answers
				.iter()
				.min_by_key(|(_, answer)| answer.at)
				.map(|(question, _)| question.clone());
			if let Some(oldest) = oldest {
				shelf.answers.remove(&oldest);
			}
		}
		shelf.answers.insert(
			asked.question,
			Answer {
				budget: asked.budget,
				counters,
				at: asked.at,
				value,
			},
		);
	}

	pub(crate) fn now(&self) -> Option<i64> {
		(self.clock)()
	}

	/// Notes the budget's counters, as the server gave them to a check that
	/// left at `at`.
	pub(crate) fn confirm(&self, budget: &str, counters: BudgetChanges, at: i64) {
		let mut shelf = self.shelf();
		if shelf
			.budgets
			.get(budget)
			.is_some_and(|known| known.at > at)
		{
			return;
		}
		shelf
			.budgets
			.insert(budget.to_owned(), Confirmed { counters, at });
		shelf
			.answers
			.retain(|_, answer| answer.budget != budget || answer.counters == counters);
	}
}

#[cfg(test)]
mod tests {
	use std::cell::Cell;

	use serde_json::json;

	use super::*;

	thread_local! {
		static NOW: Cell<i64> = const { Cell::new(1_000_000) };
	}

	fn kept() -> KeptReads {
		KeptReads::new(|| Some(NOW.get()))
	}

	fn wait(ms: i64) {
		NOW.set(NOW.get() + ms);
	}

	fn changes(register: i64) -> BudgetChanges {
		BudgetChanges {
			register,
			..Default::default()
		}
	}

	fn ask(kept: &KeptReads, token: &str, month: i32) -> Result<Arc<Value>, Asked> {
		let args = json!({"entityId": "home", "month": month});
		kept.ask("budget", "getMonth", &args, Some(token))
			.expect("a kept read")
	}

	/// Asks for a month the shelf does not have and keeps `value` for it.
	fn fill(kept: &KeptReads, month: i32, value: Value) {
		let asked = ask(kept, "me", month).err().expect("nothing kept");
		kept.keep(asked, Arc::new(value));
	}

	fn answer(kept: &KeptReads, month: i32) -> Option<Value> {
		ask(kept, "me", month).ok().map(|value| (*value).clone())
	}

	#[test]
	fn an_answer_is_used_while_the_budget_is_watched_and_unchanged() {
		let kept = kept();
		// Nothing is known about the budget yet.
		fill(&kept, 1, json!("too early"));
		kept.confirm("home", changes(1), NOW.get());
		assert_eq!(answer(&kept, 1), None);

		fill(&kept, 1, json!("one"));
		assert_eq!(answer(&kept, 1), Some(json!("one")));
		assert_eq!(answer(&kept, 2), None);
		assert!(ask(&kept, "someone else", 1).is_err());
		for _ in 0..4 {
			wait(5_000);
			kept.confirm("home", changes(1), NOW.get());
			assert_eq!(answer(&kept, 1), Some(json!("one")));
		}
		wait(CONFIRMED_MS + 1);
		assert_eq!(answer(&kept, 1), None, "nobody checked for a while");
	}

	#[test]
	fn moved_counters_and_old_age_forget_an_answer() {
		let kept = kept();
		kept.confirm("home", changes(1), NOW.get());
		fill(&kept, 1, json!("one"));
		kept.confirm("away", changes(9), NOW.get());
		assert_eq!(answer(&kept, 1), Some(json!("one")));
		kept.confirm("home", changes(2), NOW.get());
		assert_eq!(answer(&kept, 1), None);

		fill(&kept, 1, json!("two"));
		wait(OLDEST_MS + 1);
		kept.confirm("home", changes(2), NOW.get());
		assert_eq!(answer(&kept, 1), None);
	}

	#[test]
	fn a_write_forgets_answers_when_it_starts_and_when_it_ends() {
		let kept = kept();
		kept.confirm("home", changes(1), NOW.get());
		fill(&kept, 1, json!("before"));
		let writing = kept.writing("transaction", "create").expect("a write");
		assert_eq!(answer(&kept, 1), None);
		// Read while the write runs: it may or may not include it.
		fill(&kept, 1, json!("during"));
		drop(writing);
		assert_eq!(answer(&kept, 1), None);
		// Asked before a write ended, answered after it.
		let asked = ask(&kept, "me", 1).err().unwrap();
		drop(kept.writing("account", "update"));
		kept.keep(asked, Arc::new(json!("late")));
		assert_eq!(answer(&kept, 1), None);
		for (endpoint, method) in [("entity", "changes"), ("payee", "list"), ("report", "netWorth")] {
			assert!(kept.writing(endpoint, method).is_none());
		}
	}

	#[test]
	fn a_late_check_does_not_replace_a_newer_one() {
		let kept = kept();
		let early = NOW.get();
		wait(1_000);
		kept.confirm("home", changes(2), NOW.get());
		kept.confirm("home", changes(1), early);
		fill(&kept, 1, json!("two"));
		kept.confirm("home", changes(2), NOW.get());
		assert_eq!(answer(&kept, 1), Some(json!("two")));
	}

	#[test]
	fn signing_out_forgets_everything_and_the_shelf_stays_small() {
		let kept = kept();
		kept.confirm("home", changes(1), NOW.get());
		for month in 0..MOST_ANSWERS as i32 + 5 {
			wait(1);
			fill(&kept, month, json!(month));
		}
		assert_eq!(kept.shelf().answers.len(), MOST_ANSWERS);
		assert_eq!(answer(&kept, 0), None);
		assert_eq!(answer(&kept, 60), Some(json!(60)));
		kept.forget();
		assert!(kept.shelf().answers.is_empty() && kept.shelf().budgets.is_empty());
	}
}
