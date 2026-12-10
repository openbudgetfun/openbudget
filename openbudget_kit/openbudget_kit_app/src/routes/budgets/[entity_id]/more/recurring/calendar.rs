//! The dates a schedule lands on, projected from its next unposted civil
//! date. The calendar itself sits beside the schedules on the Recurring
//! screen; this route keeps old links working by opening it there.

use chrono::DateTime;
use chrono::Datelike;
use chrono::Days;
use chrono::Months;
use chrono::NaiveDate;
use chrono::NaiveTime;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_serverpod_client::Error;
use openbudget_serverpod_client::RecurrenceFrequency;
use openbudget_serverpod_client::RecurringTransaction;

use super::index::Recurring;
use crate::routes::Navigation;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct RecurringCalendar {
	pub entity_id: String,
}

/// A schedule with its dates read from the wire.
pub(crate) struct Schedule {
	pub(crate) row: RecurringTransaction,
	pub(crate) next: NaiveDate,
	pub(super) end: Option<NaiveDate>,
}

impl Schedule {
	pub(crate) fn parse(row: RecurringTransaction) -> Result<Self, Error> {
		let next = wire_date(&row.next_date)?;
		let end = row.end_date.as_deref().map(wire_date).transpose()?;
		Ok(Self { row, next, end })
	}

	/// The dates it lands on from `first` through `last`, both inclusive, as
	/// the server's poster steps them.
	pub(crate) fn dates(
		&self,
		first: NaiveDate,
		last: NaiveDate,
	) -> impl Iterator<Item = NaiveDate> {
		let last = self.end.map_or(last, |end| end.min(last));
		let cadence = Cadence::from(self.row.frequency);
		let next = (first <= last && self.next <= last)
			.then(|| cadence.on_or_after(self.next, first))
			.flatten();

		std::iter::successors(next, move |&date| cadence.advance(date))
			.take_while(move |&date| date <= last)
	}

	/// Its next `count` dates, starting with the next one.
	pub(super) fn upcoming(&self, count: usize) -> Vec<NaiveDate> {
		let last = self
			.next
			.checked_add_months(Months::new(36))
			.unwrap_or(self.next);
		self.dates(self.next, last).take(count).collect()
	}

	/// The date it last landed on, one step before its next, if it already
	/// existed then: the server posted it on that date.
	pub(super) fn last_posted(&self) -> Option<NaiveDate> {
		let last = Cadence::from(self.row.frequency).back(self.next)?;
		let made = DateTime::parse_from_rfc3339(self.row.created_at.as_deref()?).ok()?;
		(made.date_naive() <= last).then_some(last)
	}

	/// Whether its end date has passed, so it has finished rather than
	/// been paused.
	pub(super) fn ended(&self) -> bool {
		!self.row.is_active && self.end.is_some_and(|end| self.next > end)
	}
}

pub(super) fn wire_date(wire: &str) -> Result<NaiveDate, Error> {
	let date = DateTime::parse_from_rfc3339(wire).map_err(|_| Error::InvalidPayload)?;

	if date.offset().local_minus_utc() != 0 || date.time() != NaiveTime::MIN {
		return Err(Error::InvalidPayload);
	}

	Ok(date.date_naive())
}

#[derive(Clone, Copy)]
enum Cadence {
	Days(u64),
	Months(u32),
}

impl From<RecurrenceFrequency> for Cadence {
	fn from(frequency: RecurrenceFrequency) -> Self {
		match frequency {
			RecurrenceFrequency::Daily => Self::Days(1),
			RecurrenceFrequency::Weekly => Self::Days(7),
			RecurrenceFrequency::Biweekly => Self::Days(14),
			RecurrenceFrequency::Monthly => Self::Months(1),
			RecurrenceFrequency::Yearly => Self::Months(12),
		}
	}
}

impl Cadence {
	fn back(self, date: NaiveDate) -> Option<NaiveDate> {
		match self {
			Self::Days(days) => date.checked_sub_days(Days::new(days)),
			Self::Months(months) => date.checked_sub_months(Months::new(months)),
		}
	}

	fn advance(self, date: NaiveDate) -> Option<NaiveDate> {
		match self {
			Self::Days(days) => date.checked_add_days(Days::new(days)),
			Self::Months(months) => date.checked_add_months(Months::new(months)),
		}
	}

	fn on_or_after(self, mut date: NaiveDate, first: NaiveDate) -> Option<NaiveDate> {
		if date >= first {
			return Some(date);
		}

		match self {
			Self::Days(days) => {
				let gap = (first - date).num_days() as u64;
				date.checked_add_days(Days::new(gap.div_ceil(days) * days))
			}
			Self::Months(step) => {
				// The poster re-anchors after each clamp. Jump only once the day can no
				// longer clamp, or stop early when the visible month has been reached.
				while date < first && date.day() > 28 && (step == 1 || date.month() == 2) {
					date = self.advance(date)?;
				}
				if date >= first {
					return Some(date);
				}

				let gap =
					(first.year() - date.year()) * 12 + first.month() as i32 - date.month() as i32;
				let candidate = date.checked_add_months(Months::new(gap as u32 / step * step))?;
				if candidate < first {
					self.advance(candidate)
				} else {
					Some(candidate)
				}
			}
		}
	}
}

#[component]
pub fn Page(route: &RecurringCalendar, navigation: &Navigation) -> Element {
	navigation.replace(Recurring::new(route.entity_id.clone()));
	View()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn date(day: &str) -> NaiveDate {
		NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap()
	}

	#[test]
	fn projections_use_each_poster_step_and_an_inclusive_end() {
		let cases = [
			(
				"daily",
				"2028-02-28",
				"2028-03-01",
				&["2028-02-28", "2028-02-29", "2028-03-01"][..],
			),
			(
				"weekly",
				"2028-02-20",
				"2028-03-04",
				&["2028-02-20", "2028-02-27"][..],
			),
			(
				"biweekly",
				"2028-02-15",
				"2028-03-13",
				&["2028-02-15", "2028-02-29"][..],
			),
			(
				"monthly",
				"2028-01-31",
				"2028-04-28",
				&["2028-01-31", "2028-02-29", "2028-03-29"][..],
			),
			(
				"monthly",
				"2027-01-31",
				"2027-03-28",
				&["2027-01-31", "2027-02-28", "2027-03-28"][..],
			),
			(
				"yearly",
				"2024-02-29",
				"2028-02-28",
				&[
					"2024-02-29",
					"2025-02-28",
					"2026-02-28",
					"2027-02-28",
					"2028-02-28",
				][..],
			),
			("monthly", "2028-01-31", "2028-01-31", &["2028-01-31"][..]),
			("monthly", "2028-02-29", "2028-02-28", &[][..]),
		];

		for (frequency, next, end, expected) in cases {
			let row = serde_json::from_value(serde_json::json!({
				"entityId": "home", "accountId": "account", "description": "rent",
				"amountMinor": -1234, "frequency": frequency, "isActive": true,
				"nextDate": format!("{next}T00:00:00Z"), "endDate": format!("{end}T00:00:00Z"),
			}))
			.unwrap();
			let schedule = Schedule::parse(row).unwrap();
			let actual: Vec<_> = schedule
				.dates(date("2024-01-01"), date("2028-12-31"))
				.collect();
			assert_eq!(
				actual,
				expected.iter().map(|value| date(value)).collect::<Vec<_>>(),
				"{frequency} from {next} through {end}"
			);
		}
	}

	#[test]
	fn distant_months_skip_only_steps_that_keep_the_same_anchor() {
		assert_eq!(
			Cadence::Months(1).on_or_after(date("2028-01-31"), date("2032-02-01")),
			Some(date("2032-02-28"))
		);
		assert_eq!(
			Cadence::Months(12).on_or_after(date("2024-02-29"), date("2028-02-01")),
			Some(date("2028-02-28"))
		);
		assert_eq!(
			Cadence::Days(14).on_or_after(date("2028-02-15"), date("2028-03-01")),
			Some(date("2028-03-14"))
		);
	}
}
