//! Guide turns that outlive the screen that asked them.
//!
//! The server answers a turn whole, after it has read the budget and called
//! the model, which can take a minute. The person may leave the screen in
//! that time. The turn keeps running here, keyed by account and budget, and
//! its outcome waits until the screen is back. While one runs for a budget
//! no other can start, so a question is never sent twice by pressing again.

use std::cell::RefCell;
use std::collections::HashMap;

use openbudget_api::GuideEvent;

use super::failure::Failure;

/// The account generation and budget a turn belongs to.
pub(crate) type Key = (u64, String);

/// What was asked, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ask {
	/// Numbers turns, so a screen can tell its own from one it came back to.
	pub id: u64,
	pub message: String,
	/// The conversation it continues, or `None` for a new one.
	pub conversation: Option<String>,
	/// The conversations listed when it was asked, to find the one a new
	/// conversation's turn created when its reply was lost.
	pub known: Vec<String>,
}

/// How a turn ended.
#[derive(Clone, Debug)]
pub(crate) enum Outcome {
	Answered(Vec<GuideEvent>),
	Failed(Failure),
}

struct Turn {
	ask: Ask,
	outcome: Option<Outcome>,
}

thread_local! {
	static TURNS: RefCell<HashMap<Key, Turn>> = RefCell::new(HashMap::new());
	static LISTENERS: RefCell<HashMap<Key, Box<dyn Fn()>>> = RefCell::new(HashMap::new());
	static NEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
}

/// A number for the next turn.
pub(crate) fn next_id() -> u64 {
	NEXT.with(|next| {
		let id = next.get();
		next.set(id + 1);
		id
	})
}

/// Records a turn as running. Returns `false`, and records nothing, when
/// one is already running for this budget. A finished turn nobody came back
/// for is replaced; turns of an earlier account are forgotten.
pub(crate) fn begin(key: &Key, ask: Ask) -> bool {
	TURNS.with_borrow_mut(|turns| {
		turns.retain(|(generation, _), _| *generation == key.0);
		if turns.get(key).is_some_and(|turn| turn.outcome.is_none()) {
			return false;
		}
		turns.insert(key.clone(), Turn { ask, outcome: None });
		true
	})
}

/// The turn running for this budget, if any.
pub(crate) fn running(key: &Key) -> Option<Ask> {
	TURNS.with_borrow(|turns| {
		turns
			.get(key)
			.filter(|turn| turn.outcome.is_none())
			.map(|turn| turn.ask.clone())
	})
}

/// Records how the turn `id` ended and tells the screen, if one listens.
pub(crate) fn finish(key: &Key, id: u64, outcome: Outcome) {
	let stored = TURNS.with_borrow_mut(|turns| match turns.get_mut(key) {
		Some(turn) if turn.ask.id == id => {
			turn.outcome = Some(outcome);
			true
		}
		_ => false,
	});
	if stored {
		// The listener reads the outcome back, so the registry is released
		// before it runs.
		let listener = LISTENERS.with_borrow_mut(|listeners| listeners.remove(key));
		if let Some(listener) = listener {
			listener();
			LISTENERS.with_borrow_mut(|listeners| {
				listeners.entry(key.clone()).or_insert(listener);
			});
		}
	}
}

/// Takes a finished turn's outcome, once.
pub(crate) fn take_finished(key: &Key) -> Option<(Ask, Outcome)> {
	TURNS.with_borrow_mut(|turns| {
		if turns.get(key)?.outcome.is_none() {
			return None;
		}
		let turn = turns.remove(key)?;
		Some((turn.ask, turn.outcome?))
	})
}

/// Sets what runs when a turn for this budget ends. The screen sets it each
/// time it is built, so the newest screen is the one told.
pub(crate) fn listen(key: &Key, listener: impl Fn() + 'static) {
	LISTENERS.with_borrow_mut(|listeners| {
		listeners.insert(key.clone(), Box::new(listener));
	});
}

/// Forgets every turn, for tests that share a thread.
#[cfg(test)]
pub(crate) fn reset() {
	TURNS.with_borrow_mut(HashMap::clear);
	LISTENERS.with_borrow_mut(HashMap::clear);
}

#[cfg(test)]
mod tests {
	use super::*;

	fn ask(id: u64) -> Ask {
		Ask {
			id,
			message: "How much is left?".into(),
			conversation: None,
			known: Vec::new(),
		}
	}

	#[test]
	fn a_second_turn_waits_for_the_first() {
		reset();
		let key = (1, "studio".to_owned());
		assert!(begin(&key, ask(1)));
		assert!(!begin(&key, ask(2)));
		assert_eq!(running(&key).map(|ask| ask.id), Some(1));
		finish(&key, 1, Outcome::Failed(Failure::Network));
		assert!(running(&key).is_none());
		assert!(matches!(take_finished(&key), Some((_, Outcome::Failed(Failure::Network)))));
		assert!(take_finished(&key).is_none());
		assert!(begin(&key, ask(3)));
	}

	#[test]
	fn another_budget_and_another_account_do_not_wait() {
		reset();
		assert!(begin(&(1, "studio".to_owned()), ask(1)));
		assert!(begin(&(1, "home".to_owned()), ask(2)));
		// A new account forgets the old account's turns.
		assert!(begin(&(2, "studio".to_owned()), ask(3)));
		assert!(running(&(1, "studio".to_owned())).is_none());
	}

	#[test]
	fn an_outcome_for_a_replaced_turn_is_ignored() {
		reset();
		let key = (1, "studio".to_owned());
		assert!(begin(&key, ask(1)));
		finish(&key, 1, Outcome::Failed(Failure::Network));
		assert!(begin(&key, ask(2)));
		finish(&key, 1, Outcome::Failed(Failure::Unknown));
		assert_eq!(running(&key).map(|ask| ask.id), Some(2));
	}
}
