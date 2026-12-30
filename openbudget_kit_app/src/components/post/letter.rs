//! One letter: whom the payments went to, what they came to, and the presses
//! that put them in an envelope.

use leptoskit::native::EventOutcome;
use leptoskit::native::Role;
use leptoskit::native::motion::Motion;
use leptoskit::native::motion::Pose;
use leptoskit::native::motion::Spring;
use leptoskit::prelude::*;
use leptoskit_skribble::InkDrawing;
use leptoskit_skribble::Tone;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::skribble_core::InkScaling;
use openbudget_api::SortingSample;
use openbudget_api::SortingTotal;
use openbudget_api::UnsortedPayee;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::desk::Desk;
use super::desk::Destination;
use super::desk::Screen;
use crate::components::balances::activity_amount;
use crate::components::balances::named_amount;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::calm_forms::display_date;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch;
use crate::components::your_ai::mail;
use crate::components::your_ai::mail::Doodle;
use crate::theme::*;

/// What some payments come to, as spending: one figure for each currency,
/// never added together.
pub(super) fn amounts(totals: &[SortingTotal]) -> String {
	let write = |total: &SortingTotal| match totals.len() {
		1 => activity_amount(total.amount_minor, &total.currency_code),
		_ => named_amount(total.amount_minor.saturating_neg(), &total.currency_code),
	};
	totals.iter().map(write).collect::<Vec<_>>().join(" + ")
}

/// The day on a letter's postmark.
fn postmarked(date: &str) -> Option<String> {
	let day = chrono::NaiveDate::parse_from_str(date.get(..10)?, "%Y-%m-%d").ok()?;
	Some(day.format("%-d %b").to_string().to_uppercase())
}

pub(super) fn letter(screen: &Screen, desk: &Desk, letter: &UnsortedPayee) -> Element {
	let to = Destination::of(desk, letter);
	let hue = to.as_ref().map_or(SLATE, |to| hue_for(&to.name));
	let payments = En.post_payments(letter.count);
	let amount = amounts(&letter.totals);
	let enter = screen.clone();
	let main = to.is_some();
	let heading = Heading(2, letter.name.clone())
		.aria_label(En.post_letter(&letter.name, &payments, &amount))
		.test_id("post-letter-name")
		.class(DISPLAY)
		.class("min-w-0 text-2xl")
		.class(LARGE_LEADING)
		.focus_on(screen.to_letter)
		// The letter itself takes Enter as its first button does. The
		// buttons keep theirs.
		.on_key(move |key| {
			if key.key != "Enter" {
				return EventOutcome::Unhandled;
			}
			if main {
				let always = enter.desk.with_untracked(first_is_always);
				enter.file(always);
			} else {
				enter.choose();
			}
			EventOutcome::Handled
		});
	let corner = View()
		.class("relative ml-auto h-[6.625rem] w-[9.5rem] shrink-0")
		.child(
			View()
				.class("absolute right-0 top-0 rotate-[3deg]")
				.child(mail::stamp(hue, Doodle::Envelope)),
		)
		.children(postmarked(&letter.last_date).map(|day| {
			mail::postmark(Some(&day), INK).class("absolute left-0 top-[1.25rem] -rotate-[8deg]")
		}));
	let content = View()
		.class("gap-4 px-5 pb-5 pt-5 min-[600px]:px-6")
		.child(
			View()
				.class("flex-row flex-wrap items-start justify-between gap-2")
				.child(
					View()
						.class("min-w-[7.5rem] flex-1 gap-1")
						.child(heading)
						.child(
							Text(amount)
								.class(FIGURES)
								.class("text-xl")
								.class(LARGE_LEADING),
						)
						.child(Text(payments).class("text-base").class(TEXT_INK_2)),
				)
				.child(corner),
		)
		.child(samples(letter, if screen.wide { 3 } else { 2 }))
		.child(answer(screen, desk, letter, to.as_ref()));
	let behind = (desk.letter_count - 1).clamp(0, 2);
	let turned = Motion::enter(Pose::new().y(26.0).rotate(-1.5).opacity(0.0))
		.spring(Spring::GENTLE)
		.key(desk.turn);
	View()
		.role(Role::Group)
		.aria_label(En.post_place(desk.at as i64 + 1, desk.letter_count))
		.test_id("post-letter")
		.class("w-full gap-3")
		.child(place(screen, desk))
		.child(
			View()
				.class("relative w-full")
				.children((0..behind).map(sheet_behind))
				.child(
					View()
						.class("relative w-full")
						.child(sketch::paper(101, content))
						.motion(turned),
				),
		)
		.child(
			Text(En.post_keys())
				.class("hidden text-sm min-[900px]:flex")
				.class(TEXT_INK_3),
		)
}

/// A corner of the letters still to come, showing under this one.
fn sheet_behind(index: i64) -> Element {
	View()
		.aria_hidden(true)
		.class("absolute inset-0")
		.class(if index == 0 {
			"rotate-[1.2deg]"
		} else {
			"-rotate-[0.9deg]"
		})
		.child(sketch::paper(103 + index, View().class("h-full")))
}

/// Which letter this is, and the way to the one before and after.
fn place(screen: &Screen, desk: &Desk) -> Element {
	let many = desk.letters.len() > 1;
	let step = |label: &str, icon, on| {
		let screen = screen.clone();
		ledger_layout::icon_button(label, icon)
			.unavailable(desk.busy.then_some(En.post_wait()))
			.on_press(move || screen.turn(on))
	};
	View()
		.class("min-h-11 w-full flex-row items-center gap-2")
		.child(
			Text(En.post_place(desk.at as i64 + 1, desk.letter_count))
				.aria_hidden(true)
				.class("min-w-0 flex-1 text-base font-semibold")
				.class(TEXT_INK_2),
		)
		.children(many.then(|| step(En.post_previous(), Icon::Left, false)))
		.children(many.then(|| step(En.post_next(), Icon::Right, true)))
}

/// The latest `few` payments, so the person knows which ones these are.
fn samples(letter: &UnsortedPayee, few: usize) -> Element {
	let row = |sample: &SortingSample| {
		let described = if sample.description == letter.name || sample.description.is_empty() {
			sample.account_name.clone()
		} else {
			format!("{} · {}", sample.description, sample.account_name)
		};
		View()
			.role(Role::ListItem)
			.class("relative w-full flex-row items-start gap-3 py-1.5")
			.child(calm::row_rule(Rule::Light))
			.child(
				View()
					.class("min-w-0 flex-1")
					.child(Text(display_date(&sample.date)).class("text-sm font-semibold"))
					.child(Text(described).class("text-sm").class(TEXT_INK_2)),
			)
			.child(
				Text(activity_amount(sample.amount_minor, &sample.currency_code))
					.class(FIGURES)
					.class("shrink-0 text-base"),
			)
	};
	View()
		.class("w-full gap-1")
		.child(
			View()
				.role(Role::List)
				.aria_label(En.post_latest())
				.class("w-full")
				.children(letter.samples.iter().take(few).map(row)),
		)
		.children((letter.locked_count > 0).then(|| {
			Text(En.post_locked(letter.locked_count))
				.class("text-sm")
				.class(LARGE_LEADING)
				.class(TEXT_INK_2)
		}))
}

/// Whether the letter's first button makes a rule: only when the person's
/// own choices already say so, and there is a payee to make it for.
fn first_is_always(desk: &Desk) -> bool {
	desk.letter().is_some_and(|letter| {
		letter.payee_id.is_some() && Destination::of(desk, letter).is_some_and(|to| to.steady)
	})
}

fn answer(
	screen: &Screen,
	desk: &Desk,
	letter: &UnsortedPayee,
	to: Option<&Destination>,
) -> Element {
	let wait = desk.busy.then_some(En.post_wait());
	let choose = {
		let screen = screen.clone();
		move || screen.choose()
	};
	let Some(to) = to else {
		return View()
			.class("w-full gap-3")
			.child(
				Text(En.post_no_idea())
					.class("text-lg font-semibold")
					.class(LARGE_LEADING),
			)
			.child(
				sketch::SketchPrimary(En.post_choose())
					.test_id("post-main")
					.focus_on(screen.to_choose)
					.unavailable(wait)
					.on_press(choose),
			);
	};
	let press = |always: bool, first: bool| {
		let (label, hint) = if always {
			(
				En.post_always(&to.name),
				En.post_always_hint(letter.count, &to.name),
			)
		} else {
			(
				En.post_just(letter.count),
				En.post_just_hint(letter.count, &to.name),
			)
		};
		let screen = screen.clone();
		let button = if first {
			sketch::SketchPrimary(label)
				.test_id("post-main")
				.focus_on(screen.to_press)
		} else {
			sketch::SketchButton(label).test_id("post-second")
		};
		button
			.aria_label(hint)
			.class("min-w-0 max-w-full grow basis-[11rem]")
			.unavailable(wait)
			.on_press(move || screen.file(always))
	};
	let always = first_is_always(desk);
	let named = letter.payee_id.is_some();
	let replaced = letter
		.rule
		.as_ref()
		.filter(|rule| named && rule.envelope_id.as_ref() != Some(&to.id))
		.map(|rule| match &rule.envelope_name {
			Some(earlier) => En.post_replaces(&to.name, earlier),
			None => En.post_replaces_hidden(&to.name),
		});
	let note = replaced.or_else(|| (!named).then(|| En.post_no_payee().to_owned()));
	View()
		.class("w-full gap-3")
		.child(
			View()
				.class("w-full flex-row flex-wrap items-center gap-3")
				.child(envelope(hue_for(&to.name), "h-[40px] w-[52px]"))
				.child(
					View()
						.class("min-w-[7rem] max-w-full flex-1")
						.child(
							Text(if to.picked {
								En.post_into(&to.name)
							} else {
								En.post_goes_in(&to.name)
							})
							.test_id("post-destination")
							.class("text-lg font-bold")
							.class(LARGE_LEADING),
						)
						.child(
							Text(to.reason.clone())
								.class("text-sm")
								.class(LARGE_LEADING)
								.class(TEXT_INK_2),
						),
				),
		)
		.child(
			View()
				.class("w-full flex-row flex-wrap gap-3")
				.child(press(always, true))
				.children(named.then(|| press(!always, false))),
		)
		.children(note.map(|note| {
			Text(note)
				.class("text-sm")
				.class(LARGE_LEADING)
				.class(TEXT_INK_2)
		}))
		.child(
			View()
				.class("w-full flex-row flex-wrap gap-x-6")
				.child(
					calm::action(En.post_another())
						.class("max-w-full")
						.focus_on(screen.to_choose)
						.unavailable(wait)
						.on_press(choose),
				)
				.children((desk.letters.len() > 1).then(|| {
					let screen = screen.clone();
					calm::action(En.post_later())
						.unavailable(wait)
						.on_press(move || screen.turn(true))
				})),
		)
}

/// The nominal size an envelope is drawn on.
const ENVELOPE: (f64, f64) = (52.0, 40.0);

fn drawn(paths: &[(&str, Option<Tone>, Tone)]) -> Element {
	let mut drawing = InkDrawing::new(ENVELOPE.0, ENVELOPE.1, InkScaling::Fit);
	for (path, fill, pen) in paths {
		if let Some(fill) = fill {
			drawing.push_fill((*path).to_owned(), *fill);
		}
		drawing.push_stroke((*path).to_owned(), *pen, 1.8);
	}
	View().class("absolute inset-0").child(layer(&drawing))
}

/// The front of a closed envelope, in its hue.
const FRONT: &str =
	"M3 9C18 8.4 34 8.7 49 9C49.4 18 49.2 28 49 37C34 37.5 18 37.4 3 37C2.6 28 2.7 18 3 9Z";
const FLAP: &str = "M4 10C11 15.5 18.5 20.5 26 24.5C33.5 20.5 41 15.5 48 10";

/// A closed envelope in the colour its name has everywhere.
pub(super) fn envelope(hue: Hue, size: &str) -> Element {
	View()
		.aria_hidden(true)
		.class("relative shrink-0")
		.class(size)
		.child(drawn(&[
			(FRONT, Some(hue.wash), hue.pen),
			(FLAP, None, hue.pen),
		]))
}

/// The letter that was just filed, dropping into its envelope. `press` counts
/// the presses, so each one plays.
pub(super) fn tucked_in(hue: Hue, press: u64) -> Element {
	let dropped = Motion::enter(Pose::new().y(-18.0).rotate(-8.0).opacity(0.0))
		.spring(Spring::GENTLE)
		.key(press);
	View()
		.aria_hidden(true)
		.class("relative h-[48px] w-[56px] shrink-0")
		.child(drawn(&[(
			"M4 18C11 12.5 18.5 7 26 2.5C33.5 7 41 12.5 48 18",
			Some(hue.fill),
			hue.pen,
		)]))
		.child(
			drawn(&[(
				"M11 7C21 6.6 31 6.7 41 7C41.3 15 41.2 23 41 31C31 31.3 21 31.2 11 31C10.7 23 10.8 15 11 7Z",
				Some(SHEET),
				INK,
			)])
			.motion(dropped),
		)
		.child(drawn(&[(
			"M4 17C11 21.5 18.5 25.5 26 28.5C33.5 25.5 41 21.5 48 17C48.4 24 48.3 31 48 38C33.5 38.4 18.5 38.3 4 38C3.6 31 3.7 24 4 17Z",
			Some(hue.wash),
			hue.pen,
		)]))
}
