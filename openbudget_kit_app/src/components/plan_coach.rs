//! The first-payday coach: three steps that walk a new budget through its
//! first payday, set inline above the plan so it never stands in the way.
//!
//! Each step completes itself from the budget's own state, so there is
//! nothing to tick off: money arriving finishes the first, assigning it the
//! second and a target the third. Any step can be skipped and the whole
//! coach hidden. It shows only until the budget records its first spending.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::BudgetMonth;

use crate::components::calm;
use crate::components::ledger_icons::Icon;
use crate::components::plan_money;
use crate::components::plan_table::Selection;
use crate::routes::Accounts;
use crate::theme::*;

/// A finished step's marker, and the ink its tick is drawn in: the ink that
/// reads on the marker. The funded pen would vanish into it in the dark,
/// where both are the same mint.
fn done_tick() -> (leptoskit_skribble::Tone, leptoskit_skribble::Tone) {
	(FUNDED_MARKER, OPENBUDGET.on(FUNDED_MARKER))
}

/// What a step's action runs.
type Run = Box<dyn Fn() + Send + Sync>;

/// One step of the coach.
struct Step {
	title: String,
	how: &'static str,
	done: bool,
	action: Option<(&'static str, Run)>,
}

/// The coach for `month`, or nothing once the budget is past its first
/// payday, every step is done or the coach was hidden.
pub(crate) fn first_payday(month: &BudgetMonth, selection: &Selection) -> Option<Element> {
	let key = ("first-payday", month.entity_id.clone());
	let hidden = remember_keyed(&key, || false);
	let skipped = remember_keyed(&key, || [false; 3]);
	let spending = month.envelopes.iter().any(|row| row.activity_minor != 0)
		|| month.summary.uncategorized_minor != 0;
	if hidden.get() || spending {
		return None;
	}
	let assigned = month.envelopes.iter().any(|row| row.allocated_minor != 0);
	let has_money = month.summary.ready_to_assign_minor > 0 || assigned;
	let first_category = month
		.envelopes
		.iter()
		.find(|row| !row.envelope.is_hidden)
		.and_then(|row| row.envelope.id.clone());
	let steps = [
		Step {
			title: "Record your pay".into(),
			how: "Add what came in, so there is money to give a job.",
			done: has_money,
			action: Some(("Add income", {
				let navigation = selection.navigation.clone();
				let entity = month.entity_id.clone();
				Box::new(move || {
					navigation.navigate(Accounts {
						sheet: Some("add".into()),
						..Accounts::new(entity.clone())
					});
				})
			})),
		},
		Step {
			title: crate::components::envelope_demo::give_every_unit_a_job(&month.currency_code),
			how: "Fill what's needed, or type an amount into a category's Assigned.",
			done: assigned,
			action: (!plan_money::fill_plan(month).is_empty()).then(|| {
				let selection = selection.clone();
				(
					"Fill what's needed",
					Box::new(move || selection.open_sheet("fill", None)) as Run,
				)
			}),
		},
		Step {
			title: "Plan for what's coming".into(),
			how: "Give a bill or a goal a target, so Fill knows what it needs.",
			done: month.envelopes.iter().any(|row| row.goal.is_some()),
			action: first_category.map(|id| {
				let selection = selection.clone();
				(
					"Set a target",
					Box::new(move || selection.open_sheet("target", Some(&id))) as Run,
				)
			}),
		},
	];
	let skips = skipped.get();
	let current = steps
		.iter()
		.enumerate()
		.position(|(index, step)| !step.done && !skips[index]);
	let current = current?;
	let finished = steps.iter().filter(|step| step.done).count();
	let header = View()
		.class("flex-row flex-wrap items-center justify-between gap-x-3")
		.child(
			Heading(2, "Your first payday")
				.class(DISPLAY)
				.class("max-w-full text-lg leading-7"),
		)
		.child(calm::action("Hide these tips").class("shrink").on_press(move || hidden.set(true)));
	let list = View()
		.role(Role::List)
		.aria_label(format!("First payday, {finished} of 3 done"))
		.class("gap-2")
		.children(steps.into_iter().enumerate().map(|(index, step)| {
			let is_current = index == current;
			let (done_marker, tick) = done_tick();
			let marker_tone = if step.done {
				done_marker
			} else if is_current {
				SELECT
			} else {
				MIST_2
			};
			let marker = View()
				.aria_hidden(true)
				.class("size-7 shrink-0 items-center justify-center rounded-[0.875rem]")
				.class(tone_class("bg", marker_tone))
				.child(if step.done {
					Icon::Check.draw("size-4", tick)
				} else {
					Text((index + 1).to_string())
						.class(FIGURES)
						.class("text-sm leading-5")
						.class(tone_class(
							"text",
							if is_current { BALLPOINT } else { INK_3 },
						))
				});
			let state = if step.done {
				"done"
			} else if skips[index] {
				"skipped"
			} else if is_current {
				"next"
			} else {
				"to do"
			};
			let title = Text(step.title.clone())
				.aria_label(format!("Step {} of 3, {}, {state}", index + 1, step.title))
				.class(if is_current {
					"text-base leading-6 font-bold"
				} else {
					"text-base leading-6"
				})
				.class(tone_class("text", if step.done { INK_3 } else { INK }));
			let mut body = View().class("min-w-0 flex-1 gap-1").child(title);
			if is_current {
				body = body
					.child(
						Text(step.how)
							.class("text-sm")
							.class(crate::theme::TEXT_INK_2),
					)
					.child(
						View()
							.class("flex-row flex-wrap items-center gap-x-4")
							.children(step.action.map(|(label, run)| {
								calm::action(label).class("shrink font-bold").on_press(run)
							}))
							.child(
								calm::action("Skip")
									.aria_label(format!("Skip step {}: {}", index + 1, step.title))
									.on_press(move || skipped.update(|skips| skips[index] = true)),
							),
					);
			}
			View()
				.role(Role::ListItem)
				.class("flex-row items-start gap-3")
				.child(marker)
				.child(body)
		}));
	Some(
		View()
			.role(Role::Region)
			.aria_label("Your first payday")
			.test_id("plan-first-payday")
			.class("gap-3 rounded-xl border p-4")
			.class(crate::theme::BORDER_RULE)
			.class(crate::theme::BG_MIST)
			.child(header)
			.child(list),
	)
}

#[cfg(test)]
mod tests {
	use leptoskit_skribble::colorway::Appearance;

	use super::*;

	/// Each step's marker and what is drawn on it read in both appearances:
	/// the tick on a finished step at 3:1 as a mark, the step numbers at
	/// 4.5:1 as text.
	#[test]
	fn every_step_marker_shows_what_is_drawn_on_it() {
		let (done, tick) = done_tick();
		for appearance in Appearance::ALL {
			for (name, ink, marker, minimum) in [
				("tick on a finished step", tick, done, 3.0),
				("number of the next step", BALLPOINT, SELECT, 4.5),
				("number of a later step", INK_3, MIST_2, 4.5),
			] {
				let ratio = ink.get(appearance).contrast(marker.get(appearance));
				assert!(ratio >= minimum, "{appearance:?} {name}: {ratio:.2}:1");
			}
		}
	}
}
