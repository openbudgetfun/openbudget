//! Which dates to ask for next, and when to stop.
//!
//! Pure: a caller keeps the [`Walk`], makes the request [`Walk::next`] asks
//! for, and records what came back with [`Walk::after`]. SimpleFIN Bridge
//! allows 90 days a request and about 24 requests a day, and disables
//! tokens that go far past that.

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

/// How far back one walk has got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Walk {
	floor: DateTime<Utc>,
	ends_when_empty: bool,
	reached: Option<DateTime<Utc>>,
	empty_in_a_row: u32,
}

impl Walk {
	/// The first import: back until the history runs out, or [`HISTORY`].
	#[must_use]
	pub fn first_import(now: DateTime<Utc>) -> Self {
		Self {
			floor: now - HISTORY,
			ends_when_empty: true,
			reached: None,
			empty_in_a_row: 0,
		}
	}

	/// A later sync: back to the last one that worked, however long ago. A
	/// quiet stretch does not end it, because older payments may be missing.
	#[must_use]
	pub fn since(last_success: DateTime<Utc>) -> Self {
		Self {
			floor: last_success - OVERLAP,
			ends_when_empty: false,
			reached: None,
			empty_in_a_row: 0,
		}
	}

	/// The next request, given how many were already made today.
	#[must_use]
	pub fn next(&self, now: DateTime<Utc>, made_today: u32) -> Step {
		let reached_floor = self.reached.is_some_and(|reached| reached <= self.floor);
		let ran_out = self.ends_when_empty && self.empty_in_a_row >= EMPTY_WINDOWS;

		if reached_floor || ran_out {
			return Step::Done;
		}

		let end = self.reached.map_or(now, |reached| reached + OVERLAP);
		let Some(window) = Window::new((end - MAX_WINDOW).max(self.floor), end) else {
			return Step::Done;
		};

		if made_today >= DAILY_REQUESTS {
			return Step::WaitForTomorrow;
		}

		Step::Fetch(window)
	}

	/// Records an answered request. A request that failed is not recorded, so
	/// [`Walk::next`] asks for the same dates again.
	///
	/// `oldest_posted` and `complete` come from the answer's `oldest_posted`
	/// and `is_complete`.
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

	fn now() -> DateTime<Utc> {
		DateTime::from_timestamp(1_798_535_152, 0).unwrap()
	}

	fn ago(days: i64) -> DateTime<Utc> {
		now() - TimeDelta::days(days)
	}

	/// Walks to the end, answering each window from `answer`, and returns the
	/// windows as days ago.
	fn walk(
		mut walk: Walk,
		answer: impl Fn(Window) -> (Option<DateTime<Utc>>, bool),
	) -> Vec<(i64, i64)> {
		let mut windows = Vec::new();

		while let Step::Fetch(window) = walk.next(now(), 0) {
			let (oldest, complete) = answer(window);
			windows.push((
				(now() - window.start()).num_days(),
				(now() - window.end()).num_days(),
			));
			assert!(windows.len() < 50, "the walk does not end");
			walk = walk.after(window, oldest, complete);
		}

		assert_eq!(walk.next(now(), 0), Step::Done);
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
		let windows = walk(Walk::first_import(now()), |window| {
			(Some(window.start()), true)
		});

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
		assert_eq!(walk(Walk::first_import(now()), payments(&[])).len(), 2);
		// Opened 40 days ago.
		assert_eq!(walk(Walk::first_import(now()), payments(&[1, 40])).len(), 3);
		// Rested for one window, then older payments.
		assert_eq!(
			walk(Walk::first_import(now()), payments(&[10, 200])).len(),
			5
		);
	}

	#[test]
	fn a_payment_seen_again_in_the_overlap_does_not_count_as_older() {
		// Day 88 is in the first window and in the second one's overlap.
		assert_eq!(walk(Walk::first_import(now()), payments(&[88])).len(), 3);
	}

	#[test]
	fn an_empty_answer_with_a_failed_bank_does_not_end_the_walk() {
		assert_eq!(walk(Walk::first_import(now()), |_| (None, false)).len(), 9);
	}

	#[test]
	fn a_later_sync_reads_from_the_last_success_less_the_overlap() {
		assert_eq!(walk(Walk::since(ago(1)), payments(&[])), [(6, 0)]);
		assert_eq!(walk(Walk::since(ago(85)), payments(&[])), [(90, 0)]);
		// A connection that lapsed for months is caught up, quiet or not.
		assert_eq!(
			walk(Walk::since(ago(250)), payments(&[])),
			[(90, 0), (175, 85), (255, 170)]
		);
	}

	#[test]
	fn a_spent_day_waits_and_then_asks_for_the_same_dates() {
		let first = Window::new(ago(90), now()).unwrap();
		let walk = Walk::first_import(now()).after(first, Some(ago(90)), true);
		let tomorrow = now() + TimeDelta::days(1);
		let second = Step::Fetch(Window::new(ago(175), ago(85)).unwrap());

		assert_eq!(walk.next(now(), DAILY_REQUESTS - 1), second);
		assert_eq!(walk.next(now(), DAILY_REQUESTS), Step::WaitForTomorrow);
		assert_eq!(walk.next(now(), u32::MAX), Step::WaitForTomorrow);
		assert_eq!(walk.next(tomorrow, 0), second);
	}

	#[test]
	fn a_finished_walk_is_done_even_when_the_day_is_spent() {
		let window = Window::new(ago(6), now()).unwrap();
		let walk = Walk::since(ago(1)).after(window, None, true);

		assert_eq!(walk.next(now(), DAILY_REQUESTS), Step::Done);
	}

	#[test]
	fn a_clock_that_moved_back_asks_for_nothing() {
		assert_eq!(
			Walk::since(now() + TimeDelta::days(30)).next(now(), 0),
			Step::Done
		);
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
