//! Where a reply's rules and figures come from: each source with the number
//! the reply cites it by, who publishes it, when it was checked, any badge
//! that qualifies it, and a link that opens it through the app's link helper.
//! The badges are the tax screens' own, so a cited source reads the same
//! wherever it appears.

use std::sync::Arc;

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::cited::Numbered;
use crate::components::calm;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::services::tasks;
use crate::theme::DISPLAY;

/// The sources open in the sheet, and the number it was opened at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Open {
	pub sources: Arc<[Numbered]>,
	pub focus: Option<usize>,
}

/// The badge a grade earns; a primary source needs none.
fn grade_badge(grade: &str) -> Option<&'static str> {
	match grade {
		"secondary" => Some(En.tax_secondary_source_badge()),
		"inferred" => Some(En.tax_grade_inferred_badge()),
		"background" => Some(En.tax_grade_background_badge()),
		_ => None,
	}
}

fn badge(label: &str, test_id: String) -> Element {
	Text(label.to_owned())
		.test_id(test_id)
		.class("rounded-md border px-2 py-0.5 text-[0.8125rem] font-semibold")
		.class(crate::theme::BORDER_SUN_PEN)
		.class(crate::theme::TEXT_SUN_PEN)
}

/// Opens `url` with the app's link helper, saying so when it cannot.
fn open_source(url: String, problem: RwSignal<bool>) {
	tasks::spawn(async move {
		let failed = crate::receipt_entry::open_link(&url).await.is_err();
		problem.try_set(failed);
	});
}

fn card(entry: &Numbered, highlighted: bool, problem: RwSignal<bool>) -> Element {
	let source = &entry.source;
	let number = entry.number;
	let mut details = View()
		.class("min-w-0 flex-1 gap-0.5")
		.child(Text(source.title.clone()).class("w-full text-base font-semibold"));
	if !source.authority.is_empty() {
		details = details.child(Text(source.authority.clone()).class("w-full text-sm"));
	}
	if let Some(day) = source.verified_on {
		details = details.child(
			Text(En.guide_source_checked(&crate::components::calendar::date_label(day)))
				.class("w-full text-sm")
				.class(crate::theme::TEXT_INK_2),
		);
	}
	let grade = source.grade.as_deref().and_then(grade_badge);
	if grade.is_some() || source.announced {
		details = details.child(
			View()
				.class("w-full flex-row flex-wrap gap-1.5 pt-1")
				.children(grade.map(|label| {
					badge(
						label,
						format!("guide-source-{number}-{}", source.grade.as_deref().unwrap_or_default()),
					)
				}))
				.children(source.announced.then(|| {
					badge(En.tax_announced_badge(), format!("guide-source-{number}-announced"))
				})),
		);
	}
	if let Some(url) = source.url.clone() {
		let label = if source.authority.is_empty() {
			En.guide_source_open_label(&source.title)
		} else {
			En.guide_source_open(&source.authority)
		};
		details = details.child(
			Pressable(En.guide_source_open_label(&source.title))
				.role(Role::Link)
				.aria_description(url.clone())
				.class("min-h-11 flex-row items-center gap-1 self-start")
				.on_press(move || open_source(url.clone(), problem))
				.child(
					Text(label)
						.class("text-sm font-semibold")
						.class(crate::theme::TEXT_BALLPOINT),
				)
				.child(Icon::Right.draw("size-4", crate::theme::BALLPOINT)),
		);
	}
	View()
		.role(Role::Article)
		.aria_label(En.guide_citation(number as i64, &source.title))
		.test_id(format!("guide-source-{number}"))
		.class("w-full flex-row items-start gap-3 rounded-lg border-2 px-3 py-2.5")
		.class(if highlighted {
			tone_class("border", crate::theme::BALLPOINT)
		} else {
			crate::theme::BORDER_RULE.to_owned()
		})
		.child(
			Text(number.to_string())
				.aria_label(En.guide_source_number(number as i64))
				.class("min-w-7 rounded-md px-1.5 py-0.5 text-center text-sm")
				.class(crate::theme::FIGURES)
				.class(if highlighted { crate::theme::BG_SELECT } else { crate::theme::BG_MIST }),
		)
		.child(details)
}

/// The sheet. `close` puts it away.
pub(crate) fn sheet(open: &Open, problem: RwSignal<bool>, close: impl Fn() + Clone + Send + Sync + 'static) -> Element {
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(Heading(2, En.guide_sources_title()).class(DISPLAY).class("text-xl"))
		.child(ledger_layout::icon_button(En.guide_sources_close(), Icon::Close).on_press(close.clone()));
	let mut body = View()
		.test_id("guide-sources")
		.class("w-full gap-3")
		.child(
			Text(En.guide_sources_intro())
				.class("w-full text-sm")
				.class(crate::theme::TEXT_INK_2),
		)
		.children(problem.get().then(|| Alert(En.guide_source_open_failed()).class("w-full text-sm")));
	for entry in open.sources.iter() {
		body = body.child(card(entry, open.focus == Some(entry.number), problem));
	}
	ledger_layout::sheet(
		En.guide_sources_title(),
		"guide-sources-sheet",
		ledger_layout::Form::Fit,
		ledger_layout::Parts::new(ledger_layout::pane(body)).header(header),
		move || close(),
	)
}

/// The quiet controls under a cited reply: each number, which opens the
/// sheet at its source, and the count of sources, which opens it at the top.
pub(crate) fn controls(
	numbers: &[(usize, String)],
	count: usize,
	open: impl Fn(Option<usize>) + Clone + Send + Sync + 'static,
) -> Element {
	let mut row = View()
		.role(Role::Group)
		.aria_label(En.guide_sources_title())
		.class("w-full flex-row flex-wrap items-center gap-1.5");
	for (number, title) in numbers {
		let number = *number;
		let open = open.clone();
		row = row.child(
			Pressable(En.guide_citation(number as i64, &calm_title(title)))
				.class("min-h-11 min-w-11 items-center justify-center rounded-lg px-2")
				.class(crate::theme::HOVER_BG_SELECT)
				.on_press(move || open(Some(number)))
				.child(
					Text(number.to_string())
						.class("min-w-7 rounded-md px-1.5 py-0.5 text-center text-sm")
						.class(crate::theme::FIGURES)
						.class(crate::theme::BG_SELECT),
				),
		);
	}
	row.child(calm::action(En.guide_sources_button(count as i64)).on_press(move || open(None)))
}

/// A source title as it is spoken.
fn calm_title(title: &str) -> String {
	super::mask::amounts(title)
}
