//! Read-only projections from each active schedule's next unposted civil date.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::DateTime;
use chrono::Datelike;
use chrono::Days;
use chrono::Months;
use chrono::NaiveDate;
use chrono::NaiveTime;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::WiredButton;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::components;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::Error;
use openbudget_serverpod_client::RecurrenceFrequency;
use openbudget_serverpod_client::RecurringTransaction;

use super::index::frequency_label;
use super::index::schedule_amount;
use crate::components::sketch::SketchButton;
use crate::components::sketch::sketch_card;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Recurring;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::session::{self};
use crate::services::tasks;
use crate::theme;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct RecurringCalendar {
	pub entity_id: String,
}

struct Schedule {
	row: RecurringTransaction,
	next: NaiveDate,
	end: Option<NaiveDate>,
}

impl Schedule {
	fn parse(row: RecurringTransaction) -> Result<Self, Error> {
		let next = wire_date(&row.next_date)?;
		let end = row.end_date.as_deref().map(wire_date).transpose()?;
		Ok(Self { row, next, end })
	}

	fn dates(&self, first: NaiveDate, last: NaiveDate) -> impl Iterator<Item = NaiveDate> {
		let last = self.end.map_or(last, |end| end.min(last));
		let cadence = Cadence::from(self.row.frequency);
		let next = (first <= last && self.next <= last)
			.then(|| cadence.on_or_after(self.next, first))
			.flatten();

		std::iter::successors(next, move |&date| cadence.advance(date))
			.take_while(move |&date| date <= last)
	}
}

fn wire_date(wire: &str) -> Result<NaiveDate, Error> {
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

struct CalendarData {
	schedules: Vec<Schedule>,
	accounts: HashMap<String, Account>,
}

impl CalendarData {
	fn project(&self, first: NaiveDate, last: NaiveDate) -> [Vec<&Schedule>; 31] {
		let mut days = [const { Vec::new() }; 31];

		for schedule in &self.schedules {
			for date in schedule.dates(first, last) {
				days[date.day0() as usize].push(schedule);
			}
		}

		days
	}
}

#[derive(Clone)]
enum Stage {
	Loading,
	Unavailable,
	Ready {
		data: Arc<CalendarData>,
		month: NaiveDate,
		selected: Option<NaiveDate>,
	},
}

#[derive(Clone)]
struct Screen {
	navigation: Navigation,
	route: RecurringCalendar,
	session: Session,
	generation: u64,
	stage: RwSignal<Stage>,
}

impl Screen {
	fn is_current(&self) -> bool {
		self.navigation.current() == self.route.clone().into()
			&& self.stage.try_get_untracked().is_some()
	}

	fn active(&self) -> bool {
		self.is_current() && self.session.generation() == self.generation
	}

	fn check_active(&self) -> Result<(), Error> {
		self.active().then_some(()).ok_or(Error::Transport)
	}

	fn load(&self) {
		let screen = self.clone();

		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let screen = &screen;
					async move {
						let entity = &screen.route.entity_id;
						screen.check_active()?;
						let month = client
							.list_entity_summaries(&token)
							.await?
							.into_iter()
							.find(|summary| summary.entity.id.as_ref() == Some(entity))
							.map(|summary| summary.month)
							.ok_or(Error::InvalidPayload)?;
						let initial_month =
							NaiveDate::from_ymd_opt(month / 100, (month % 100) as u32, 1)
								.filter(|date| supported_month(*date))
								.ok_or(Error::InvalidPayload)?;

						screen.check_active()?;
						let rows = client.list_recurring(&token, entity).await?;
						if rows.iter().any(|row| row.entity_id != *entity) {
							return Err(Error::InvalidPayload);
						}
						let schedules = rows
							.into_iter()
							.filter(|row| row.is_active)
							.map(Schedule::parse)
							.collect::<Result<_, _>>()?;

						screen.check_active()?;
						let accounts = client
							.list_accounts(&token, entity)
							.await?
							.into_iter()
							.filter(|account| account.entity_id == *entity)
							.filter_map(|account| Some((account.id.clone()?, account)))
							.collect();

						Ok((
							initial_month,
							CalendarData {
								schedules,
								accounts,
							},
						))
					}
				})
				.await;

			if !screen.is_current() {
				return;
			}

			if matches!(result, Err(SessionError::SignedOut)) && !screen.session.is_signed_in() {
				screen.navigation.replace(Login);
			} else if screen.active() {
				screen.stage.set(match result {
					Ok((month, data)) => {
						Stage::Ready {
							month,
							data: Arc::new(data),
							selected: None,
						}
					}
					Err(_) => Stage::Unavailable,
				});
			}
		});
	}

	fn change_date(&self, from: NaiveDate, to: NaiveDate) {
		if !self.active() {
			return;
		}

		self.stage.update(|stage| {
			if let Stage::Ready {
				month, selected, ..
			} = stage
				&& *month == from
			{
				if to.month() == from.month() && to.year() == from.year() {
					*selected = Some(to);
				} else {
					*month = to;
					*selected = None;
				}
			}
		});
	}
}

fn supported_month(date: NaiveDate) -> bool {
	(1000..=9999).contains(&date.year())
}

fn month_button(
	screen: &Screen,
	month: NaiveDate,
	target: Option<NaiveDate>,
	label: &str,
	name: &str,
	seed: i64,
) -> Element {
	let target = target.filter(|date| supported_month(*date));
	let screen = screen.clone();
	WiredButton::builder()
		.theme(theme::OPENBUDGET)
		.label(label)
		.seed(seed)
		.variant(ButtonVariant::Secondary)
		.class("shrink-0 min-w-11 px-3 py-2")
		.disabled(target.is_none())
		.on_press(move || {
			if let Some(target) = target {
				screen.change_date(month, target);
			}
		})
		.build()
		.aria_label(name)
}

fn day_button(
	screen: &Screen,
	month: NaiveDate,
	date: NaiveDate,
	count: usize,
	selected: bool,
) -> Element {
	let day = date.format("%A, %B %-d, %Y");
	let label = match count {
		0 => format!("{day}, no projections"),
		1 => format!("{day}, 1 projection"),
		_ => format!("{day}, {count} projections"),
	};
	let marker = if count > 0 { "•" } else { " " };
	let variant = if selected {
		ButtonVariant::Primary
	} else {
		ButtonVariant::Secondary
	};
	let ink = components::button(variant, 30 + i64::from(date.day()), theme::OPENBUDGET);
	let screen = screen.clone();

	Pressable(label)
		.class("flex-1 min-w-0 h-12 items-center justify-center")
		.class(tone_class("text", ink.content_tone()))
		.aria_pressed(selected)
		.children(
			selected.then(|| layer(&ink.drawing())).into_iter().chain([
				Text(date.day().to_string())
					.class("text-base")
					.class(theme::FIGURES),
				Text(marker).class("text-xs").aria_hidden(true),
			]),
		)
		.on_press(move || screen.change_date(month, date))
}

fn detail(data: &CalendarData, day: NaiveDate, schedules: &[&Schedule]) -> Element {
	let heading = Heading(2, day.format("%A, %B %-d, %Y").to_string())
		.class("text-xl")
		.class(theme::DISPLAY);
	let mut detail = View().class("gap-2 px-3").child(heading);

	if schedules.is_empty() {
		return detail.child(Text("No projected occurrences on this day.").role(Role::Status));
	}

	detail = detail.children(schedules.iter().map(|schedule| {
		let row = &schedule.row;
		let account = data.accounts.get(&row.account_id);
		let account_label = account.map_or_else(
			|| "Account unavailable".to_owned(),
			|account| format!("{} · {}", account.name, account.currency_code),
		);
		sketch_card(
			View()
				.class("gap-1")
				.child(
					View()
						.class("flex-row flex-wrap justify-between gap-x-2")
						.child(
							Heading(3, &row.description)
								.class("text-lg")
								.class(theme::DISPLAY),
						)
						.child(
							Text(schedule_amount(row, account))
								.class("text-lg")
								.class(theme::FIGURES),
						),
				)
				.child(Text(format!(
					"{account_label} · {}",
					frequency_label(row.frequency)
				))),
		)
	}));

	detail
}

fn calendar(
	screen: &Screen,
	data: &CalendarData,
	month: NaiveDate,
	selected: Option<NaiveDate>,
) -> Element {
	let previous = month.checked_sub_months(Months::new(1));
	let next = month.checked_add_months(Months::new(1));
	let last = next
		.and_then(|next| next.pred_opt())
		.expect("four-digit month has a last day");
	let days = data.project(month, last);
	let offset = month.weekday().num_days_from_monday();
	let weeks = (offset + last.day()).div_ceil(7);
	let controls = View()
		.class("flex-row items-center justify-between px-3")
		.child(month_button(
			screen,
			month,
			previous,
			"‹",
			"Previous month",
			25,
		))
		.child(
			Heading(2, month.format("%B %Y").to_string())
				.class("text-xl text-center")
				.class(theme::DISPLAY),
		)
		.child(month_button(screen, month, next, "›", "Next month", 26));
	let weekdays = View().class("w-full flex-row").children(
		["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
			.into_iter()
			.map(|name| {
				View()
					.class("flex-1 min-w-0 items-center")
					.child(Text(name).class("text-sm"))
			}),
	);
	let grid = View()
		.role(Role::Group)
		.aria_label("Projected occurrences by date")
		.child(weekdays)
		.children((0..weeks).map(|week| {
			View()
				.class("w-full flex-row")
				.children((0..7).map(|weekday| {
					let slot = week * 7 + weekday;
					let Some(index) = slot.checked_sub(offset).filter(|index| *index < last.day())
					else {
						return View().class("flex-1 min-w-0").aria_hidden(true);
					};
					let date = month
						.with_day(index + 1)
						.expect("day is in the visible month");
					day_button(
						screen,
						month,
						date,
						days[index as usize].len(),
						selected == Some(date),
					)
				}))
		}));
	let selected = selected.map_or_else(
		|| {
			Text("Select a day to see its projections.")
				.class("px-3")
				.role(Role::Status)
		},
		|day| detail(data, day, &days[day.day0() as usize]),
	);

	View()
		.class("w-full gap-3")
		.child(controls)
		.child(grid)
		.child(selected)
}

#[component]
pub fn Page(route: &RecurringCalendar, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message()).role(Role::Alert);
	};
	if !session.is_signed_in() {
		navigation.replace(Login);
		return View();
	}

	let generation = session.generation();
	let key = (&route.entity_id, generation);
	let screen = Screen {
		navigation: navigation.clone(),
		route: route.clone(),
		session,
		generation,
		stage: remember_keyed(&key, || Stage::Loading),
	};
	let initial = screen.clone();
	remember_keyed(&key, move || initial.load());

	let body = match screen.stage.get() {
		Stage::Loading => {
			Text("Loading recurring calendar…")
				.class("px-3")
				.role(Role::Status)
		}
		Stage::Unavailable => {
			let screen = screen.clone();
			View()
				.class("gap-3 px-3")
				.child(Text("Could not load the recurring calendar.").role(Role::Alert))
				.child(SketchButton("Retry loading calendar").on_press(move || {
					if screen.active() && matches!(screen.stage.get_untracked(), Stage::Unavailable)
					{
						screen.stage.set(Stage::Loading);
						screen.load();
					}
				}))
		}
		Stage::Ready {
			data,
			month,
			selected,
		} => calendar(&screen, &data, month, selected),
	};
	let back = SketchButton("‹ Recurring list")
		.aria_label("Back to recurring transactions")
		.on_press(move || {
			if !screen.active() {
				return;
			}

			let list = Recurring {
				entity_id: screen.route.entity_id.clone(),
			};
			if screen.navigation.previous() != Some(list.clone().into())
				|| !screen.navigation.back()
			{
				screen.navigation.replace(list);
			}
		});

	ScrollView()
		.class("h-screen w-full shrink-0 items-center px-1 pt-3 pb-6")
		.child(
			View()
				.class("w-full max-w-2xl shrink-0 gap-4")
				.child(
					View()
						.class("gap-3 px-3")
						.child(back)
						.child(
							Heading(1, "Recurring calendar")
								.class("text-2xl")
								.class(theme::DISPLAY),
						)
						.child(Text(
							"Projected occurrences. See Accounts for posted transactions.",
						)),
				)
				.child(body),
		)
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
