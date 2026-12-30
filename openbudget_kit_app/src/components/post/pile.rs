//! The pile of what was sorted without asking, by the person's rules and
//! habits or by a connected AI app, each with a way back.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::SortedPile;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::desk::Desk;
use super::desk::Load;
use super::desk::Screen;
use super::letter;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::theme::*;

/// Shown once something has been sorted without asking.
pub(super) fn section(screen: &Screen, desk: &Desk) -> Option<Element> {
	(desk.filed_count > 0 || desk.pile.open).then(|| {
		let open = desk.pile.open;
		let toggle = screen.clone();
		let label = if desk.filed_count > 0 {
			En.post_sorted_count(desk.filed_count)
		} else {
			En.post_sorted().to_owned()
		};
		View()
			.test_id("post-sorted")
			.class("w-full max-w-[40rem] gap-2")
			.child(
				calm_forms::disclosure(&label, open)
					.class("self-start")
					.on_press(move || toggle.toggle_pile()),
			)
			.children(open.then(|| contents(screen, desk)))
	})
}

fn contents(screen: &Screen, desk: &Desk) -> Element {
	let Some(page) = &desk.pile.page else {
		let screen = screen.clone();
		return match desk.pile.load {
			Load::Failed => calm::error_retry(En.post_sorted_failed(), move || screen.read_pile()),
			_ => calm::status(En.post_sorted_loading()),
		};
	};
	let wait = desk.busy.then_some(En.post_wait());
	let all = (page.entry_count > 0).then(|| {
		let screen = screen.clone();
		calm::action(En.post_take_all())
			.class("self-start")
			.unavailable(wait)
			.on_press(move || screen.take_back(None))
	});
	let more = (page.group_count > page.items.len() as i64).then(|| {
		let screen = screen.clone();
		calm::action(En.post_more())
			.class("self-start")
			.on_press(move || screen.more_piles())
	});
	View()
		.class("w-full gap-2")
		.child(
			Text(En.post_sorted_hint())
				.class("text-base")
				.class(LARGE_LEADING)
				.class(TEXT_INK_2),
		)
		.child(
			View()
				.role(Role::List)
				.aria_label(En.post_sorted())
				.class("w-full")
				.children(page.items.iter().map(|pile| row(screen, pile, wait))),
		)
		.children(more)
		.children(all)
}

fn row(screen: &Screen, pile: &SortedPile, wait: Option<&'static str>) -> Element {
	let by = match pile.filing.as_str() {
		"rule" => En.post_by_rule(),
		"app" => En.post_by_app(),
		_ => En.post_by_history(),
	};
	let screen = screen.clone();
	let taken = pile.clone();
	View()
		.role(Role::ListItem)
		.class("relative w-full flex-row items-center gap-3 py-2")
		.child(calm::row_rule(Rule::Light))
		.child(letter::envelope(
			hue_for(&pile.envelope_name),
			"h-[32px] w-[40px]",
		))
		.child(
			View()
				.class("min-w-0 flex-1")
				.child(Text(pile.name.clone()).class("text-base font-bold"))
				.child(
					Text(format!(
						"{} · {}",
						En.post_sorted_row(&En.post_payments(pile.count), &pile.envelope_name),
						letter::amounts(&pile.totals)
					))
					.class("text-sm")
					.class(TEXT_INK_2),
				)
				.child(Text(by).class("text-[0.8125rem] font-semibold").class(
					if pile.filing == "app" {
						TEXT_BALLPOINT
					} else {
						TEXT_INK_3
					},
				)),
		)
		.child(
			calm::action(En.post_take_back())
				.class("shrink-0")
				.aria_label(En.post_take_back_name(&pile.name, &pile.envelope_name))
				.unavailable(wait)
				.on_press(move || screen.take_back(Some(taken.clone()))),
		)
}
