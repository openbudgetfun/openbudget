//! Where a tracked notice stands today: what is due now, until when, what
//! it becomes after that, and the next dated action.
//!
//! The server fills each notice's stages and deadlines from the letter and
//! the rules; this only reads them against today, the same way the Money
//! guide's `list_notices` does. Nothing here pays or submits anything.

use chrono::Datelike;
use chrono::NaiveDate;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_serverpod_client::Notice;
use openbudget_serverpod_client::NoticeAction;
use openbudget_serverpod_client::NoticeDeadline;
use openbudget_serverpod_client::NoticeKind;

/// What a notice costs today and next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Outlook {
	/// What is due today, when a stage applies.
	pub(crate) due_now: Option<i64>,
	/// Whether `due_now` is a ceiling ("up to").
	pub(crate) due_now_up_to: bool,
	/// The last day the price due now holds.
	pub(crate) holds_until: Option<NaiveDate>,
	/// What it becomes the day after.
	pub(crate) next: Option<i64>,
	pub(crate) next_up_to: bool,
	/// The first dated action from today on.
	pub(crate) next_deadline: Option<(NoticeDeadline, NaiveDate)>,
}

impl Outlook {
	/// What missing `holds_until` costs, when the next price is known.
	pub(crate) fn miss_cost(&self) -> Option<i64> {
		match (self.due_now, self.next) {
			(Some(now), Some(next)) if next > now => Some(next - now),
			_ => None,
		}
	}
}

/// A civil date as Serverpod sends it (`YYYY-MM-DDT00:00:00.000Z`).
pub(crate) fn civil(wire: &str) -> Option<NaiveDate> {
	NaiveDate::parse_from_str(wire.get(..10)?, "%Y-%m-%d").ok()
}

/// Where `notice` stands on `today`.
pub(crate) fn outlook(notice: &Notice, today: NaiveDate) -> Outlook {
	let mut stages: Vec<_> = notice
		.stages
		.iter()
		.map(|stage| (stage, stage.until.as_deref().and_then(civil)))
		.collect();
	// Dated stages in order, then the one without an end.
	stages.sort_by_key(|(_, until)| until.unwrap_or(NaiveDate::MAX));
	let now = stages
		.iter()
		.position(|(_, until)| until.is_none_or(|until| until >= today));
	let (due_now, due_now_up_to, holds_until) = match now {
		Some(index) => {
			let (stage, until) = stages[index];
			(Some(stage.amount_minor), stage.up_to, until)
		}
		None => (None, false, None),
	};
	let after = now
		.filter(|_| holds_until.is_some())
		.and_then(|index| stages.get(index + 1));
	let next_deadline = notice
		.deadlines
		.iter()
		.filter_map(|deadline| Some((deadline.clone(), civil(&deadline.due_on)?)))
		.filter(|(_, day)| *day >= today)
		.min_by_key(|(deadline, day)| (*day, deadline.action as u8));
	Outlook {
		due_now,
		due_now_up_to,
		holds_until,
		next: after.map(|(stage, _)| stage.amount_minor),
		next_up_to: after.is_some_and(|(stage, _)| stage.up_to),
		next_deadline,
	}
}

/// Whole days from `today` to `day`.
pub(crate) fn days_left(day: NaiveDate, today: NaiveDate) -> i64 {
	(day - today).num_days()
}

/// One price step on a notice, as it is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Price {
	/// "Until Monday 14 December", or "After that".
	pub(crate) when: String,
	pub(crate) amount: String,
	/// Whether this is the price today.
	pub(crate) now: bool,
}

/// Every price step from today on, in date order: what the notice costs
/// until each date, then after the last one.
pub(crate) fn prices(notice: &Notice, today: NaiveDate) -> Vec<Price> {
	let mut stages: Vec<_> = notice
		.stages
		.iter()
		.map(|stage| (stage, stage.until.as_deref().and_then(civil)))
		.filter(|(_, until)| until.is_none_or(|until| until >= today))
		.collect();
	stages.sort_by_key(|(_, until)| until.unwrap_or(NaiveDate::MAX));
	stages
		.iter()
		.enumerate()
		.map(|(index, (stage, until))| {
			let amount =
				openbudget_money::format_minor_for_code(stage.amount_minor, &notice.currency_code);
			Price {
				when: match until {
					Some(until) => En.notice_price_until(&due_name(*until, today)),
					None => En.notice_price_after().to_owned(),
				},
				amount: if stage.up_to {
					En.notices_up_to(&amount)
				} else {
					amount
				},
				now: index == 0,
			}
		})
		.collect()
}

/// What can follow when a notice is left unpaid or unanswered, beyond the
/// prices it prints, for the kinds where the rules say.
pub(crate) fn escalation(kind: NoticeKind) -> Option<&'static str> {
	match kind {
		NoticeKind::CouncilPcn => Some(En.notice_escalation_council_pcn()),
		NoticeKind::PrivateParkingCharge => Some(En.notice_escalation_private()),
		NoticeKind::SpeedingNotice => Some(En.notice_escalation_speeding()),
		NoticeKind::FixedPenalty => Some(En.notice_escalation_fixed_penalty()),
		NoticeKind::LatePaymentFee => Some(En.notice_escalation_card_fee()),
		NoticeKind::OverdraftCharge | NoticeKind::BankCharge => {
			Some(En.notice_escalation_bank_fee())
		}
		NoticeKind::CourtFine | NoticeKind::Other => None,
	}
}

/// What a notice is, in words.
pub(crate) fn kind_label(kind: NoticeKind) -> &'static str {
	match kind {
		NoticeKind::CouncilPcn => En.jot_notice_council_pcn(),
		NoticeKind::PrivateParkingCharge => En.jot_notice_private_parking(),
		NoticeKind::SpeedingNotice => En.jot_notice_speeding(),
		NoticeKind::FixedPenalty => En.jot_notice_fixed_penalty(),
		NoticeKind::CourtFine => En.jot_notice_court_fine(),
		NoticeKind::LatePaymentFee => En.jot_notice_late_fee(),
		NoticeKind::OverdraftCharge => En.jot_notice_overdraft(),
		NoticeKind::BankCharge => En.jot_notice_bank_charge(),
		NoticeKind::Other => En.jot_notice_other(),
	}
}

/// A dated action, as the start of a sentence.
pub(crate) fn action_label(action: NoticeAction) -> &'static str {
	match action {
		NoticeAction::PayReduced => En.notice_action_pay_reduced(),
		NoticeAction::Challenge => En.notice_action_challenge(),
		NoticeAction::Appeal => En.notice_action_appeal(),
		NoticeAction::NameDriver => En.notice_action_name_driver(),
		NoticeAction::Respond => En.notice_action_respond(),
		NoticeAction::Complain => En.notice_action_complain(),
		NoticeAction::Ombudsman => En.notice_action_ombudsman(),
		NoticeAction::Pay => En.notice_action_pay(),
	}
}

/// How to do a dated action, in general terms. The letter's own steps,
/// when it gives them, come first.
pub(crate) fn action_how(action: NoticeAction) -> &'static str {
	match action {
		NoticeAction::PayReduced => En.notices_how_pay_reduced(),
		NoticeAction::Pay => En.notices_how_pay(),
		NoticeAction::Challenge => En.notices_how_challenge(),
		NoticeAction::Appeal => En.notices_how_appeal(),
		NoticeAction::NameDriver => En.notices_how_name_driver(),
		NoticeAction::Respond => En.notices_how_respond(),
		NoticeAction::Complain => En.notices_how_complain(),
		NoticeAction::Ombudsman => En.notices_how_ombudsman(),
	}
}

/// How a date to act by is said: "today", "tomorrow", else the weekday,
/// day and month, with the year when it is not this one.
pub(crate) fn due_name(day: NaiveDate, today: NaiveDate) -> String {
	match (day - today).num_days() {
		0 => En.jot_today().into(),
		1 => En.jot_tomorrow().into(),
		_ if day.year() == today.year() => day.format("%A %-d %B").to_string(),
		_ => day.format("%A %-d %B %Y").to_string(),
	}
}

/// A civil date as Serverpod takes it: UTC midnight.
pub(crate) fn wire_date(day: NaiveDate) -> String {
	format!("{}T00:00:00.000Z", day.format("%Y-%m-%d"))
}

#[cfg(test)]
mod tests {
	use openbudget_serverpod_client::NoticeAction;
	use openbudget_serverpod_client::NoticeKind;
	use openbudget_serverpod_client::NoticeStage;
	use openbudget_serverpod_client::NoticeStatus;

	use super::*;

	fn day(y: i32, m: u32, d: u32) -> NaiveDate {
		NaiveDate::from_ymd_opt(y, m, d).unwrap()
	}

	fn wire(day: NaiveDate) -> String {
		wire_date(day)
	}

	fn pcn() -> Notice {
		Notice {
			id: Some("n1".into()),
			entity_id: "e1".into(),
			kind: NoticeKind::CouncilPcn,
			status: NoticeStatus::Open,
			issuer: "Hackney Council".into(),
			reference: Some("HK1".into()),
			currency_code: "GBP".into(),
			full_amount_minor: 8000,
			issued_on: wire(day(2026, 12, 1)),
			offence_on: None,
			stages: vec![
				NoticeStage {
					amount_minor: 12000,
					until: None,
					up_to: false,
				},
				NoticeStage {
					amount_minor: 4000,
					until: Some(wire(day(2026, 12, 14))),
					up_to: false,
				},
				NoticeStage {
					amount_minor: 8000,
					until: Some(wire(day(2026, 12, 28))),
					up_to: false,
				},
			],
			deadlines: vec![
				NoticeDeadline {
					action: NoticeAction::Pay,
					due_on: wire(day(2026, 12, 28)),
					from_letter: false,
				},
				NoticeDeadline {
					action: NoticeAction::PayReduced,
					due_on: wire(day(2026, 12, 14)),
					from_letter: true,
				},
				NoticeDeadline {
					action: NoticeAction::Challenge,
					due_on: wire(day(2026, 12, 28)),
					from_letter: false,
				},
			],
			appeal_to: None,
			steps: None,
			paid_minor: None,
			paid_on: None,
			remind_by_email: true,
			note: None,
		}
	}

	#[test]
	fn a_pcn_costs_the_reduced_amount_until_its_last_day_then_the_full_amount() {
		let notice = pcn();
		let early = outlook(&notice, day(2026, 12, 6));
		assert_eq!(early.due_now, Some(4000));
		assert_eq!(early.holds_until, Some(day(2026, 12, 14)));
		assert_eq!(early.next, Some(8000));
		assert_eq!(early.miss_cost(), Some(4000));
		assert_eq!(
			early.next_deadline.as_ref().map(|(d, _)| d.action),
			Some(NoticeAction::PayReduced)
		);

		// The last day still holds the reduced price.
		assert_eq!(outlook(&notice, day(2026, 12, 14)).due_now, Some(4000));

		let late = outlook(&notice, day(2026, 12, 15));
		assert_eq!(late.due_now, Some(8000));
		assert_eq!(late.next, Some(12000));
		// On the same day, challenging sorts before paying.
		assert_eq!(
			late.next_deadline.as_ref().map(|(d, _)| d.action),
			Some(NoticeAction::Challenge)
		);

		let after = outlook(&notice, day(2027, 1, 2));
		assert_eq!(after.due_now, Some(12000));
		assert_eq!(after.holds_until, None);
		assert_eq!(after.next, None);
		assert_eq!(after.miss_cost(), None);
		assert!(after.next_deadline.is_none());
	}

	#[test]
	fn a_notice_without_stages_has_no_price_today() {
		let mut notice = pcn();
		notice.stages.clear();
		let today = outlook(&notice, day(2026, 12, 6));
		assert_eq!(today.due_now, None);
		assert_eq!(today.miss_cost(), None);
		assert_eq!(civil("2026-12-14T00:00:00.000Z"), Some(day(2026, 12, 14)));
		assert_eq!(civil("nope"), None);
		assert_eq!(days_left(day(2026, 12, 14), day(2026, 12, 6)), 8);
	}

	#[test]
	fn prices_run_from_today_with_the_last_open_ended() {
		let notice = pcn();
		let prices = prices(&notice, day(2026, 12, 6));
		assert_eq!(
			prices
				.iter()
				.map(|price| (price.when.as_str(), price.amount.as_str(), price.now))
				.collect::<Vec<_>>(),
			[
				("Until Monday 14 December", "£40.00", true),
				("Until Monday 28 December", "£80.00", false),
				("After that", "£120.00", false),
			]
		);
		// A step whose date has passed is no longer shown.
		let later = super::prices(&notice, day(2026, 12, 20));
		assert_eq!(later.len(), 2);
		assert!(later[0].now && later[0].amount == "£80.00");
		assert!(escalation(NoticeKind::CouncilPcn).is_some());
		assert!(escalation(NoticeKind::Other).is_none());
	}

	#[test]
	fn dates_are_said_from_today() {
		let today = day(2026, 12, 6);
		assert_eq!(due_name(today, today), "today");
		assert_eq!(due_name(day(2026, 12, 7), today), "tomorrow");
		assert_eq!(due_name(day(2026, 12, 14), today), "Monday 14 December");
		assert_eq!(due_name(day(2027, 1, 4), today), "Monday 4 January 2027");
		assert_eq!(wire_date(day(2026, 12, 14)), "2026-12-14T00:00:00.000Z");
	}
}
