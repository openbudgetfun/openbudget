//! Which dates to ask for next, and when to stop.
//!
//! Pure: a caller keeps the [`Walk`], says what its accounts need, makes the
//! request [`Walk::next`] asks for, and records what came back with
//! [`Walk::after`]. SimpleFIN Bridge allows 90 days a request and about 24
//! requests a day, and disables tokens that go far past that.

use chrono::DateTime;
use chrono::TimeDelta;
use chrono::Utc;

/// The most one request may cover.
pub const MAX_WINDOW: TimeDelta = TimeDelta::days(90);

/// How far windows overlap. Banks add and re-date payments for a few days.
pub const OVERLAP: TimeDelta = TimeDelta::days(5);

/// How far back a first import goes: nine requests at most.
pub const HISTORY: TimeDelta = TimeDelta::days(730);

/// The most requests to make for one access address in a day, half of what
/// the provider allows.
pub const DAILY_REQUESTS: u32 = 12;

/// How many windows in a row must be empty before the history is taken to
/// have ended. One is not enough: a savings account can rest for a quarter.
const EMPTY_WINDOWS: u32 = 2;

/// A span of posting dates: from `start`, up to but not including `end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
	start: DateTime<Utc>,
	end: DateTime<Utc>,
}

impl Window {
	/// Returns `None` when the span is empty, reversed or over [`MAX_WINDOW`].
	#[must_use]
	pub fn new(start: DateTime<Utc>, end: DateTime<Utc>) -> Option<Self> {
		(start < end && end - start <= MAX_WINDOW).then_some(Self { start, end })
	}

	#[must_use]
	pub fn start(&self) -> DateTime<Utc> {
		self.start
	}

	#[must_use]
	pub fn end(&self) -> DateTime<Utc> {
		self.end
	}
}

/// What to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
	Fetch(Window),
	/// Today's requests are spent. The same walk continues tomorrow.
	WaitForTomorrow,
	Done,
}

/// What the accounts a walk reads still need from it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Needs {
	/// The earliest day up to which one of them already has everything.
	pub kept_to: Option<DateTime<Utc>>,
	/// Whether one of them has never been read to the end of its history.
	pub history: bool,
}

/// How far back one walk has got. One request reads every account, so what
/// they need can change with each answer: an account that has just appeared
/// needs its whole history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Walk {
	began: DateTime<Utc>,
	reached: Option<DateTime<Utc>>,
	empty_in_a_row: u32,
}

impl Walk {
	#[must_use]
	pub fn begin(now: DateTime<Utc>) -> Self {
		Self {
			began: now,
			reached: None,
			empty_in_a_row: 0,
		}
	}

	/// The walk that had got this far, as its accessors gave it.
	#[must_use]
	pub fn resume(began: DateTime<Utc>, reached: DateTime<Utc>, empty_in_a_row: u32) -> Self {
		Self {
			began,
			reached: Some(reached),
			empty_in_a_row,
		}
	}

	#[must_use]
	pub fn began(&self) -> DateTime<Utc> {
		self.began
	}

	/// The day it has reached, or none before its first answer.
	#[must_use]
	pub fn reached(&self) -> Option<DateTime<Utc>> {
		self.reached
	}

	#[must_use]
	pub fn empty_in_a_row(&self) -> u32 {
		self.empty_in_a_row
	}

	/// The next request, given how many were already made today.
	///
	/// The first one always goes out, so that every walk hears how each bank
	/// is. After it, a history ends when it runs out or at [`HISTORY`], and a
	/// quiet stretch does not end the way back to what is already kept,
	/// because older payments may be missing.
	#[must_use]
	pub fn next(&self, needs: Needs, made_today: u32) -> Step {
		let kept = needs.kept_to.map(|kept_to| kept_to - OVERLAP);
		let window = match self.reached {
			None => {
				let earliest = self.began - MAX_WINDOW;
				let start = if needs.history {
					earliest
				} else {
					kept.map_or(earliest, |kept| kept.max(earliest))
				};
				Window::new(start, self.began)
			}
			Some(reached) => {
				let seeks_history = needs.history && self.empty_in_a_row < EMPTY_WINDOWS;
				let history = seeks_history.then(|| self.began - HISTORY);
				let end = reached + OVERLAP;
				kept.into_iter()
					.chain(history)
					.min()
					.filter(|floor| *floor < reached)
					.and_then(|floor| Window::new((end - MAX_WINDOW).max(floor), end))
			}
		};

		match window {
			None => Step::Done,
			Some(_) if made_today >= DAILY_REQUESTS => Step::WaitForTomorrow,
			Some(window) => Step::Fetch(window),
		}
	}

	/// Records an answered request. A request that failed is not recorded, so
	/// [`Walk::next`] asks for the same dates again.
	///
	/// `oldest_posted` is when the oldest payment of the accounts that need
	/// their history posted, and `complete` whether the answer said nothing
	/// was missing.
	#[must_use]
	pub fn after(
		mut self,
		window: Window,
		oldest_posted: Option<DateTime<Utc>>,
		complete: bool,
	) -> Self {
		// A payment inside the overlap was already seen, so it is not news.
		let found_older =
			oldest_posted.is_some_and(|oldest| self.reached.is_none_or(|reached| oldest < reached));

		self.empty_in_a_row = if found_older || !complete {
			0
		} else {
			self.empty_in_a_row + 1
		};
		self.reached = Some(window.start);
		self
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const NEW: Needs = Needs {
		kept_to: None,
		history: true,
	};

	fn now() -> DateTime<Utc> {
		DateTime::from_timestamp(1_798_535_152, 0).unwrap()
	}

	fn ago(days: i64) -> DateTime<Utc> {
		now() - TimeDelta::days(days)
	}

	fn kept(days: i64) -> Needs {
		Needs {
			kept_to: Some(ago(days)),
			history: false,
		}
	}

	/// Walks to the end, answering each window from `answer`, and returns the
	/// windows as days ago.
	fn walk(
		needs: impl Fn(&Walk) -> Needs,
		answer: impl Fn(Window) -> (Option<DateTime<Utc>>, bool),
	) -> Vec<(i64, i64)> {
		let mut walk = Walk::begin(now());
		let mut windows = Vec::new();

		while let Step::Fetch(window) = walk.next(needs(&walk), 0) {
			let (oldest, complete) = answer(window);
			windows.push((
				(now() - window.start()).num_days(),
				(now() - window.end()).num_days(),
			));
			assert!(windows.len() < 50, "the walk does not end");
			walk = walk.after(window, oldest, complete);
			// Every step can be the last before the server restarts.
			walk = Walk::resume(walk.began(), walk.reached().unwrap(), walk.empty_in_a_row());
		}

		assert_eq!(walk.next(needs(&walk), 0), Step::Done);
		windows
	}

	/// A bank whose payments are on these days ago.
	fn payments(days: &[i64]) -> impl Fn(Window) -> (Option<DateTime<Utc>>, bool) {
		move |window| {
			let oldest = days
				.iter()
				.map(|days| ago(*days))
				.filter(|date| (window.start()..window.end()).contains(date))
				.min();
			(oldest, true)
		}
	}

	#[test]
	fn a_busy_account_is_walked_back_two_years_inside_every_limit() {
		let windows = walk(|_| NEW, |window| (Some(window.start()), true));

		assert_eq!(
			windows,
			[
				(90, 0),
				(175, 85),
				(260, 170),
				(345, 255),
				(430, 340),
				(515, 425),
				(600, 510),
				(685, 595),
				(730, 680),
			]
		);
		assert!(windows.len() < DAILY_REQUESTS as usize);

		for (start, end) in &windows {
			assert!(start - end <= MAX_WINDOW.num_days());
		}

		for pair in windows.windows(2) {
			assert_eq!(pair[0].0 - pair[1].1, OVERLAP.num_days());
		}
	}

	#[test]
	fn the_walk_stops_after_two_empty_windows_and_not_after_one() {
		// Nothing at all.
		assert_eq!(walk(|_| NEW, payments(&[])).len(), 2);
		// Opened 40 days ago.
		assert_eq!(walk(|_| NEW, payments(&[1, 40])).len(), 3);
		// Rested for one window, then older payments.
		assert_eq!(walk(|_| NEW, payments(&[10, 200])).len(), 5);
	}

	#[test]
	fn a_payment_seen_again_in_the_overlap_does_not_count_as_older() {
		// Day 88 is in the first window and in the second one's overlap.
		assert_eq!(walk(|_| NEW, payments(&[88])).len(), 3);
	}

	#[test]
	fn an_empty_answer_with_a_failed_bank_does_not_end_the_walk() {
		assert_eq!(walk(|_| NEW, |_| (None, false)).len(), 9);
	}

	#[test]
	fn a_later_sync_reads_from_what_is_kept_less_the_overlap() {
		assert_eq!(walk(|_| kept(1), payments(&[])), [(6, 0)]);
		assert_eq!(walk(|_| kept(85), payments(&[])), [(90, 0)]);
		// A connection that lapsed for months is caught up, quiet or not.
		assert_eq!(
			walk(|_| kept(250), payments(&[])),
			[(90, 0), (175, 85), (255, 170)]
		);
	}

	#[test]
	fn what_an_answer_shows_can_send_a_walk_further_back_or_end_it() {
		// A new account appears in a sync that began as a short one.
		let appears = |walk: &Walk| {
			if walk.reached().is_none() {
				kept(1)
			} else {
				Needs {
					history: true,
					..kept(1)
				}
			}
		};
		assert_eq!(
			walk(appears, payments(&[3, 40])),
			[(6, 0), (91, 1), (176, 86), (261, 171)]
		);
		// One with a gap is caught up though the new one has no history left.
		let gap = |_: &Walk| {
			Needs {
				history: true,
				..kept(400)
			}
		};
		assert_eq!(walk(gap, payments(&[])).last(), Some(&(405, 340)));
		// The bank that was behind turns out to be still unreadable.
		let failing = |walk: &Walk| {
			if walk.reached().is_none() {
				kept(400)
			} else {
				Needs::default()
			}
		};
		assert_eq!(walk(failing, payments(&[])), [(90, 0)]);
	}

	#[test]
	fn a_spent_day_waits_and_then_asks_for_the_same_dates() {
		let first = Window::new(ago(90), now()).unwrap();
		let walk = Walk::begin(now()).after(first, Some(ago(90)), true);
		let second = Step::Fetch(Window::new(ago(175), ago(85)).unwrap());

		assert_eq!(walk.next(NEW, DAILY_REQUESTS - 1), second);
		assert_eq!(walk.next(NEW, DAILY_REQUESTS), Step::WaitForTomorrow);
		assert_eq!(walk.next(NEW, u32::MAX), Step::WaitForTomorrow);
		assert_eq!(walk.next(NEW, 0), second);
	}

	#[test]
	fn a_finished_walk_is_done_even_when_the_day_is_spent() {
		let window = Window::new(ago(6), now()).unwrap();
		let walk = Walk::begin(now()).after(window, None, true);

		assert_eq!(walk.next(kept(1), DAILY_REQUESTS), Step::Done);
	}

	#[test]
	fn a_clock_that_moved_back_asks_for_nothing() {
		assert_eq!(Walk::begin(now()).next(kept(-30), 0), Step::Done);
	}

	#[test]
	fn a_window_is_never_empty_reversed_or_over_ninety_days() {
		assert!(Window::new(ago(90), now()).is_some());
		assert!(Window::new(ago(91), now()).is_none());
		assert!(Window::new(ago(90) - TimeDelta::seconds(1), now()).is_none());
		assert!(Window::new(now(), now()).is_none());
		assert!(Window::new(now(), ago(1)).is_none());
	}
}
