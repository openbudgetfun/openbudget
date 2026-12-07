//! The note for a fine, penalty or fee letter read by the model.
//!
//! It says what is due and by when, what missing that date costs, and
//! what else the letter dates. Only facts printed on the letter are shown;
//! the server works out any date the letter leaves out once the notice is
//! tracked. Nothing here pays, challenges or submits anything.

use chrono::NaiveDate;
use openbudget_intake::Intake;
use openbudget_intake::Notice;
use openbudget_intake::NoticeAction as Action;
use openbudget_intake::NoticeKind;
use openbudget_intake::PartyRole;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_serverpod_client as wire;

use super::Act;
use super::Budget;
use super::Button;
use super::Consequence;
use super::Kind;
use super::Note;
use super::amount_name;
use crate::components::jot::Tracked;
use crate::routes;
use crate::services::notices;
use crate::services::notices::due_name;
use crate::services::notices::wire_date;
use crate::services::reader::Material;
use crate::theme::MoneyState;

/// The longest issuer name shown or kept, in characters.
const MAX_ISSUER: usize = 120;

pub(super) fn note(
	material: &Material,
	intake: &Intake,
	notice: &Notice,
	tracked: &Tracked,
	budget: &Budget<'_>,
) -> Note {
	match tracked {
		Tracked::Done(tracked) => tracked_note(material, tracked, budget),
		_ => printed(material, intake, notice, tracked, budget),
	}
}

/// A tracked notice: what is due by when as the server worked it out,
/// every price from today on, and what follows if it is left unpaid.
fn tracked_note(material: &Material, notice: &wire::Notice, budget: &Budget<'_>) -> Note {
	let today = budget.today;
	let currency = notice.currency_code.as_str();
	let outlook = notices::outlook(notice, today);
	let mut note = Note::new(
		Kind::Notice,
		En.jot_notice_tracked_label(notices::kind_label(notice.kind)),
	);
	note = match (&outlook.next_deadline, outlook.due_now, outlook.holds_until) {
		(_, Some(amount), Some(until)) if amount > 0 => note
			.words(En.jot_notice_pay_by(&amount_name(amount, currency), &due_name(until, today))),
		(Some((deadline, day)), ..) => note.words(En.jot_notice_act_by(
			notices::action_label(deadline.action),
			&due_name(*day, today),
		)),
		(None, Some(amount), None) if amount > 0 => {
			note.words(En.notices_due(&amount_name(amount, currency)))
		}
		_ => note.words(En.jot_notice_reminders()),
	};
	if let Some(cost) = outlook.miss_cost() {
		note.consequence = Some(Consequence {
			before: En.jot_notice_miss_before().into(),
			figure: amount_name(cost, currency),
			after: En.jot_notice_miss_after().into(),
			state: MoneyState::Overspent,
		});
	}
	note.prices = notices::prices(notice, today);
	note.warning = notices::escalation(notice.kind).map(str::to_owned);
	note = note.line(match &notice.reference {
		Some(reference) => En.jot_notice_from_ref(&notice.issuer, reference),
		None => En.jot_notice_from(&notice.issuer),
	});
	note = note.line(En.jot_notice_reminders()).primary(Button::new(
		En.jot_notice_see_steps(),
		Act::Go {
			to: routes::FinesAndFees {
				entity_id: budget.entity_id.to_owned(),
			}
			.into(),
			said: En.notices_title().to_owned(),
			other: None,
		},
	));
	if material.takes_back() {
		note = note.quiet(Button::new(En.jot_notice_add_back(), Act::AddBack));
	}
	match &notice.id {
		Some(id) => note.quiet(Button::new(En.jot_notice_stop(), Act::Untrack(id.clone()))),
		None => note,
	}
}

/// What the letter prints, before it is tracked or when tracking it did
/// not happen.
fn printed(
	material: &Material,
	intake: &Intake,
	notice: &Notice,
	tracked: &Tracked,
	budget: &Budget<'_>,
) -> Note {
	let today = budget.today;
	let currency = notice_currency(notice, budget);
	let reduced_until = reduced_until(notice);
	let issuer = issuer(intake);
	let mut note = Note::new(Kind::Notice, kind_label(notice.notice_kind));

	note = match (notice.reduced_amount, reduced_until) {
		(Some(reduced), Some(until)) => {
			note = note.words(En.jot_notice_pay_reduced_by(
				&amount_name(reduced.minor, currency),
				&due_name(until, today),
			));
			if let Some(full) = notice.full_amount
				&& full.minor > reduced.minor
			{
				note.consequence = Some(Consequence {
					before: En.jot_notice_miss_before().into(),
					figure: amount_name(full.minor - reduced.minor, currency),
					after: En.jot_notice_miss_after().into(),
					state: MoneyState::Overspent,
				});
			}
			note
		}
		_ => {
			if let Some(next) = next_deadline(notice, today) {
				note.words(En.jot_notice_act_by(
					action_label(next.action),
					&due_name(next.due_on.naive(), today),
				))
			} else if let (Some(full), Some(reduced)) = (notice.full_amount, notice.reduced_amount)
			{
				note.words(En.jot_notice_asks_or_reduced(
					&amount_name(full.minor, currency),
					&amount_name(reduced.minor, currency),
				))
			} else if let Some(full) = notice.full_amount {
				note.words(En.jot_notice_asks(&amount_name(full.minor, currency)))
			} else {
				note.words(En.jot_notice_no_dates())
			}
		}
	};

	let trackable = notice.trackable();
	if !trackable {
		note = note.line(En.jot_notice_needs());
	} else if let Some(state) = match tracked {
		Tracked::Tracking => Some(En.jot_notice_tracking()),
		Tracked::Failed => Some(En.jot_notice_not_tracked()),
		Tracked::Stopped => Some(En.jot_notice_stopped()),
		Tracked::No | Tracked::Done(_) => None,
	} {
		note = note.line(state);
	} else if notice.notice_kind == NoticeKind::SpeedingNotice {
		note = note.line(En.jot_notice_section172());
	} else if let Some(challenge) = notice
		.deadlines
		.iter()
		.filter(|deadline| matches!(deadline.action, Action::Challenge | Action::Appeal))
		.map(|deadline| deadline.due_on.naive())
		.filter(|day| *day >= today)
		.min()
	{
		note = note.line(En.jot_notice_challenge_by(&due_name(challenge, today)));
	} else if reduced_until.is_none() && notice.deadlines.is_empty() {
		note = note.line(En.jot_notice_track_to_date());
	}
	if let Some(issuer) = &issuer {
		note = note.line(match &notice.reference {
			Some(reference) => En.jot_notice_from_ref(issuer, reference.trim()),
			None => En.jot_notice_from(issuer),
		});
	}

	let guide = Button::new(En.jot_open_guide(), Act::Guide);
	if trackable
		&& *tracked != Tracked::Tracking
		&& let Some(draft) = draft(notice, currency, issuer.clone())
	{
		note = note.primary(Button::new(
			En.jot_notice_track(),
			Act::TrackNotice(Box::new(draft)),
		));
		if material.takes_back() {
			note = note.quiet(Button::new(En.jot_notice_add_back(), Act::AddBack));
		}
		note.quiet(guide)
	} else {
		note = note.primary(guide);
		if material.takes_back() {
			note = note.quiet(Button::new(En.jot_notice_add_back(), Act::AddBack));
		}
		note
	}
}

/// What tracking the fine or fee letter `intake` found sends, when its
/// date and amount were read: the amounts' currency, else `fallback`.
pub(crate) fn draft_for(intake: &Intake, fallback: &str) -> Option<wire::NoticeDraft> {
	if intake.kind != openbudget_intake::Kind::PenaltyNotice {
		return None;
	}
	let notice = intake.notice.as_ref().filter(|notice| notice.trackable())?;
	let currency = notice
		.full_amount
		.or(notice.reduced_amount)
		.or(notice.stages.first().map(|stage| stage.amount))
		.map_or(fallback, |money| money.currency.as_str());
	draft(notice, currency, issuer(intake))
}

/// What the server is sent to track the notice: only what the letter
/// prints. The server fills in any date the letter leaves out.
pub(super) fn draft(
	notice: &Notice,
	currency: &str,
	issuer: Option<String>,
) -> Option<wire::NoticeDraft> {
	let kind = wire_kind(notice.notice_kind);
	let issued_on = notice.issued_on?.naive();
	let full = match notice.full_amount {
		Some(full) => full.minor,
		None if notice.notice_kind == NoticeKind::SpeedingNotice => 0,
		None => return None,
	};
	Some(wire::NoticeDraft {
		kind,
		issuer: issuer.unwrap_or_else(|| kind_label(notice.notice_kind).to_owned()),
		reference: notice.reference.as_ref().map(|text| text.trim().to_owned()),
		currency_code: currency.to_owned(),
		full_amount_minor: full,
		reduced_amount_minor: notice.reduced_amount.map(|money| money.minor),
		issued_on: wire_date(issued_on),
		offence_on: notice.offence_on.map(|day| wire_date(day.naive())),
		by_post: notice.by_post,
		stages: notice
			.stages
			.iter()
			.map(|stage| wire::NoticeStage {
				amount_minor: stage.amount.minor,
				until: stage.until.map(|day| wire_date(day.naive())),
				up_to: false,
			})
			.collect(),
		deadlines: notice
			.deadlines
			.iter()
			.map(|deadline| wire::NoticeDeadline {
				action: wire_action(deadline.action),
				due_on: wire_date(deadline.due_on.naive()),
				from_letter: true,
			})
			.collect(),
		appeal_to: notice.appeal_to.as_ref().map(|text| text.trim().to_owned()),
		steps: (!notice.steps.is_empty()).then(|| {
			notice
				.steps
				.iter()
				.map(|step| step.text.trim().to_owned())
				.collect()
		}),
		remind_by_email: true,
		note: None,
	})
}

/// The currency the letter's amounts are in, else the budget's.
fn notice_currency<'a>(notice: &Notice, budget: &Budget<'a>) -> &'a str {
	notice
		.full_amount
		.or(notice.reduced_amount)
		.or(notice.stages.first().map(|stage| stage.amount))
		.map(|money| money.currency.as_str())
		.unwrap_or(budget.currency)
}

/// The last day the reduced amount holds, as printed: its stage's end, else
/// the date to pay the reduced amount by.
fn reduced_until(notice: &Notice) -> Option<NaiveDate> {
	let reduced = notice.reduced_amount?;
	notice
		.stages
		.iter()
		.find(|stage| stage.amount.minor == reduced.minor)
		.and_then(|stage| stage.until)
		.or_else(|| {
			notice
				.deadlines
				.iter()
				.find(|deadline| deadline.action == Action::PayReduced)
				.map(|deadline| deadline.due_on)
		})
		.map(|day| day.naive())
}

/// The first printed deadline from today on.
fn next_deadline(notice: &Notice, today: NaiveDate) -> Option<&openbudget_intake::NoticeDeadline> {
	notice
		.deadlines
		.iter()
		.filter(|deadline| deadline.due_on.naive() >= today)
		.min_by_key(|deadline| deadline.due_on.naive())
}

fn issuer(intake: &Intake) -> Option<String> {
	intake
		.parties
		.iter()
		.find(|party| party.role == PartyRole::Issuer)
		.map(|party| {
			party
				.name
				.trim()
				.chars()
				.take(MAX_ISSUER)
				.collect::<String>()
		})
		.filter(|name| !name.is_empty())
}

fn kind_label(kind: NoticeKind) -> &'static str {
	notices::kind_label(wire_kind(kind))
}

fn action_label(action: Action) -> &'static str {
	notices::action_label(wire_action(action))
}

fn wire_kind(kind: NoticeKind) -> wire::NoticeKind {
	match kind {
		NoticeKind::CouncilPcn => wire::NoticeKind::CouncilPcn,
		NoticeKind::PrivateParkingCharge => wire::NoticeKind::PrivateParkingCharge,
		NoticeKind::SpeedingNotice => wire::NoticeKind::SpeedingNotice,
		NoticeKind::FixedPenalty => wire::NoticeKind::FixedPenalty,
		NoticeKind::CourtFine => wire::NoticeKind::CourtFine,
		NoticeKind::LatePaymentFee => wire::NoticeKind::LatePaymentFee,
		NoticeKind::OverdraftCharge => wire::NoticeKind::OverdraftCharge,
		NoticeKind::BankCharge => wire::NoticeKind::BankCharge,
		NoticeKind::Other => wire::NoticeKind::Other,
	}
}

fn wire_action(action: Action) -> wire::NoticeAction {
	match action {
		Action::PayReduced => wire::NoticeAction::PayReduced,
		Action::Challenge => wire::NoticeAction::Challenge,
		Action::Appeal => wire::NoticeAction::Appeal,
		Action::NameDriver => wire::NoticeAction::NameDriver,
		Action::Respond => wire::NoticeAction::Respond,
		Action::Complain => wire::NoticeAction::Complain,
		Action::Ombudsman => wire::NoticeAction::Ombudsman,
		Action::Pay => wire::NoticeAction::Pay,
	}
}

#[cfg(test)]
mod tests {
	use std::sync::Arc;

	use openbudget_reader_client::ReceiptCodes;

	use super::*;
	use crate::services::reader::Back;
	use crate::services::reader::MediaType;

	/// Sunday 6 December 2026.
	fn today() -> NaiveDate {
		NaiveDate::from_ymd_opt(2026, 12, 6).unwrap()
	}

	fn budget() -> Budget<'static> {
		Budget {
			entity_id: "home",
			today: today(),
			currency: "GBP",
			month: None,
			categories: &[],
			accounts: &[],
			payees: &[],
			default_account: None,
			books: false,
			ready: true,
			phone: false,
			plan: false,
		}
	}

	fn photo() -> Material {
		Material::File {
			name: "Letter.jpg".into(),
			mime: MediaType::Jpeg,
			bytes: Arc::new(vec![0xff, 0xd8, 0xff]),
			receipt_qr_codes: ReceiptCodes::default(),
			back: None,
		}
	}

	fn read(notice: serde_json::Value, issuer: &str) -> (Intake, Notice) {
		let intake: Intake = serde_json::from_value(serde_json::json!({
			"kind": "penalty_notice", "confidence": "high",
			"parties": [{"role": "issuer", "name": issuer}],
			"notice": notice,
			"actions": [{"summary": "Track it.", "change": {"type": "track_notice"}}]
		}))
		.unwrap();
		let notice = intake.notice.clone().unwrap();
		(intake, notice)
	}

	fn note_for(material: &Material, intake: &Intake, notice: &Notice) -> Note {
		super::note(material, intake, notice, &Tracked::No, &budget())
	}

	#[test]
	fn a_pcn_without_printed_dates_says_both_prices_and_tracks_what_the_letter_prints() {
		let (intake, notice) = read(
			serde_json::json!({
				"notice_kind": "council_pcn", "reference": "FH40021877",
				"issued_on": "2026-12-01",
				"full_amount": {"minor": 11000, "currency": "GBP"},
				"reduced_amount": {"minor": 5500, "currency": "GBP"},
				"steps": [
					{"action": "pay", "text": "Pay online using the PCN number."},
					{"action": "challenge", "text": "Write to Parking Services within 28 days."}
				]
			}),
			"London Borough of Fernhale",
		);
		let note = note_for(&photo(), &intake, &notice);
		assert_eq!(note.kind, Kind::Notice);
		assert_eq!(note.label, "Parking penalty from a council");
		assert_eq!(
			note.sentence_text(),
			"It asks for £110.00, or £55.00 if paid early."
		);
		assert_eq!(note.lines.len(), 2);
		assert_eq!(note.lines[0], En.jot_notice_track_to_date());
		assert_eq!(
			note.lines[1],
			"From London Borough of Fernhale, reference FH40021877."
		);
		let Some(Act::TrackNotice(draft)) = note.primary.as_ref().map(|button| &button.act) else {
			panic!("expected Track, got {:?}", note.primary);
		};
		assert_eq!(draft.kind, wire::NoticeKind::CouncilPcn);
		assert_eq!(draft.issuer, "London Borough of Fernhale");
		assert_eq!(draft.reference.as_deref(), Some("FH40021877"));
		assert_eq!(draft.issued_on, "2026-12-01T00:00:00.000Z");
		assert_eq!(
			(draft.full_amount_minor, draft.reduced_amount_minor),
			(11000, Some(5500))
		);
		assert!(draft.stages.is_empty() && draft.deadlines.is_empty());
		assert_eq!(draft.steps.as_ref().map(Vec::len), Some(2));
		assert!(draft.remind_by_email);
		assert_eq!(
			note.quiet.iter().map(|b| &b.act).collect::<Vec<_>>(),
			[&Act::AddBack, &Act::Guide]
		);

		// With the back read, the back is not asked for again.
		let letter = photo()
			.with_back(Back {
				mime: MediaType::Png,
				bytes: Arc::new(b"\x89PNG\r\n\x1a\n".to_vec()),
			})
			.unwrap();
		let note = note_for(&letter, &intake, &notice);
		assert_eq!(
			note.quiet.iter().map(|b| &b.act).collect::<Vec<_>>(),
			[&Act::Guide]
		);
	}

	#[test]
	fn a_printed_reduced_date_says_what_missing_it_costs() {
		let (intake, notice) = read(
			serde_json::json!({
				"notice_kind": "private_parking_charge", "reference": "PC-77",
				"issued_on": "2026-12-02",
				"full_amount": {"minor": 10000, "currency": "GBP"},
				"reduced_amount": {"minor": 6000, "currency": "GBP"},
				"stages": [
					{"amount": {"minor": 6000, "currency": "GBP"}, "until": "2026-12-15"},
					{"amount": {"minor": 10000, "currency": "GBP"}}
				],
				"deadlines": [{"action": "challenge", "due_on": "2026-12-29"}],
				"appeal_to": "POPLA"
			}),
			"Parkwise Ltd",
		);
		let note = note_for(&photo(), &intake, &notice);
		assert_eq!(
			note.sentence_text(),
			"Pay £60.00 by Tuesday 15 December to keep the reduced price."
		);
		let consequence = note.consequence.as_ref().unwrap();
		assert_eq!(consequence.text(), "Missing that date costs £40.00 more.");
		assert_eq!(consequence.state, MoneyState::Overspent);
		assert_eq!(
			note.lines[0],
			"You can challenge it until Tuesday 29 December. Paying ends a challenge."
		);
		let Some(Act::TrackNotice(draft)) = note.primary.as_ref().map(|button| &button.act) else {
			panic!("expected Track");
		};
		assert_eq!(
			draft.stages[0].until.as_deref(),
			Some("2026-12-15T00:00:00.000Z")
		);
		assert_eq!(draft.deadlines[0].action, wire::NoticeAction::Challenge);
		assert!(draft.deadlines[0].from_letter);
		assert_eq!(draft.appeal_to.as_deref(), Some("POPLA"));
	}

	#[test]
	fn a_speeding_notice_warns_about_naming_the_driver() {
		let (intake, notice) = read(
			serde_json::json!({
				"notice_kind": "speeding_notice", "issued_on": "2026-12-03",
				"offence_on": "2026-11-28", "by_post": true,
				"deadlines": [{"action": "name_driver", "due_on": "2026-12-31"}]
			}),
			"Westmarch Constabulary",
		);
		let note = note_for(&photo(), &intake, &notice);
		assert_eq!(note.label, "Speeding notice");
		assert_eq!(
			note.sentence_text(),
			"Name the driver by Thursday 31 December."
		);
		assert!(note.consequence.is_none());
		assert_eq!(note.lines[0], En.jot_notice_section172());
		let Some(Act::TrackNotice(draft)) = note.primary.as_ref().map(|button| &button.act) else {
			panic!("expected Track");
		};
		assert_eq!(draft.full_amount_minor, 0);
		assert!(draft.by_post);
		assert_eq!(
			draft.offence_on.as_deref(),
			Some("2026-11-28T00:00:00.000Z")
		);
	}

	#[test]
	fn a_notice_without_its_date_asks_the_guide_instead_of_tracking() {
		let (intake, notice) = read(
			serde_json::json!({
				"notice_kind": "council_pcn",
				"full_amount": {"minor": 13000, "currency": "GBP"}
			}),
			"Transport for London",
		);
		let note = note_for(&photo(), &intake, &notice);
		assert_eq!(note.sentence_text(), "It asks for £130.00.");
		assert_eq!(note.lines[0], En.jot_notice_needs());
		assert_eq!(note.primary.as_ref().map(|b| &b.act), Some(&Act::Guide));
		assert_eq!(
			note.quiet.iter().map(|b| &b.act).collect::<Vec<_>>(),
			[&Act::AddBack]
		);
	}

	#[test]
	fn a_read_letter_is_tracked_without_a_press_and_then_shows_every_price() {
		let (intake, notice) = read(
			serde_json::json!({
				"notice_kind": "council_pcn", "reference": "FH40021877",
				"issued_on": "2026-12-01",
				"full_amount": {"minor": 11000, "currency": "GBP"},
				"reduced_amount": {"minor": 5500, "currency": "GBP"}
			}),
			"London Borough of Fernhale",
		);
		let draft = draft_for(&intake, "EUR").unwrap();
		assert_eq!(draft.currency_code, "GBP");
		assert_eq!(draft.issuer, "London Borough of Fernhale");

		// While it is tracked, nothing asks to be pressed.
		let tracking = super::note(&photo(), &intake, &notice, &Tracked::Tracking, &budget());
		assert_eq!(tracking.lines[0], En.jot_notice_tracking());
		assert_eq!(tracking.primary.as_ref().map(|b| &b.act), Some(&Act::Guide));

		let wire_day = |d: u32| wire_date(NaiveDate::from_ymd_opt(2026, 12, d).unwrap());
		let tracked = wire::Notice {
			id: Some("notice-1".into()),
			entity_id: "home".into(),
			kind: wire::NoticeKind::CouncilPcn,
			status: wire::NoticeStatus::Open,
			issuer: "London Borough of Fernhale".into(),
			reference: Some("FH40021877".into()),
			currency_code: "GBP".into(),
			full_amount_minor: 11000,
			issued_on: wire_day(1),
			offence_on: None,
			stages: vec![
				wire::NoticeStage {
					amount_minor: 5500,
					until: Some(wire_day(14)),
					up_to: false,
				},
				wire::NoticeStage {
					amount_minor: 11000,
					until: Some(wire_day(28)),
					up_to: false,
				},
				wire::NoticeStage {
					amount_minor: 16500,
					until: None,
					up_to: false,
				},
			],
			deadlines: vec![wire::NoticeDeadline {
				action: wire::NoticeAction::PayReduced,
				due_on: wire_day(14),
				from_letter: false,
			}],
			appeal_to: None,
			steps: None,
			paid_minor: None,
			paid_on: None,
			remind_by_email: true,
			note: None,
		};
		let note = super::note(
			&photo(),
			&intake,
			&notice,
			&Tracked::Done(Box::new(tracked)),
			&budget(),
		);
		assert_eq!(note.label, "Tracked · Parking penalty from a council");
		assert_eq!(
			note.sentence_text(),
			"Pay £55.00 by Monday 14 December to keep that price."
		);
		assert_eq!(
			note.consequence.as_ref().unwrap().text(),
			"Missing that date costs £55.00 more."
		);
		assert_eq!(
			note.prices
				.iter()
				.map(|price| format!("{}: {}", price.when, price.amount))
				.collect::<Vec<_>>(),
			[
				"Until Monday 14 December: £55.00",
				"Until Monday 28 December: £110.00",
				"After that: £165.00",
			]
		);
		assert_eq!(
			note.warning.as_deref(),
			Some(En.notice_escalation_council_pcn())
		);
		assert!(matches!(
			note.primary.as_ref().map(|b| &b.act),
			Some(Act::Go { .. })
		));
		assert_eq!(
			note.quiet.iter().map(|b| &b.act).collect::<Vec<_>>(),
			[&Act::AddBack, &Act::Untrack("notice-1".into())]
		);

		// A letter without its date is not tracked.
		let (undated, _) = read(
			serde_json::json!({"notice_kind": "council_pcn",
				"full_amount": {"minor": 13000, "currency": "GBP"}}),
			"Transport for London",
		);
		assert!(draft_for(&undated, "GBP").is_none());
	}
}
