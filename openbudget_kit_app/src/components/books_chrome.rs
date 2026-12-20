//! The frame every Books view shares: the title, the views as segments,
//! and the one primary action, New entry.
//!
//! Wide windows carry the segments in the header beside the title. Phones
//! set them in a bar along the bottom, under the thumb, the way Reflect sets
//! its periods; the title keeps the way back to More and the primary.
use leptoskit::native::FocusRequest;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::components;

use crate::components::budget_navigation::back_to_more;
use crate::components::calm;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::chip;
use crate::navigation;
use crate::routes::Books;
use crate::routes::JournalNew;
use crate::routes::Journals;
use crate::routes::Navigation;
use crate::routes::Receipts;
use crate::routes::Route;
use crate::theme::BODY;
use crate::theme::DISPLAY;
use crate::theme::LARGE_LEADING;
use crate::theme::OPENBUDGET;

/// One of the ways to look at the books. Each lives in the address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Segment {
	TrialBalance,
	Chart,
	Entries,
	Receipts,
}

impl Segment {
	const ALL: [Self; 4] = [
		Self::TrialBalance,
		Self::Chart,
		Self::Entries,
		Self::Receipts,
	];

	/// The tab's spoken name, which holds the words on the tab.
	fn label(self) -> &'static str {
		match self {
			Self::TrialBalance => "Overview",
			Self::Chart => "Chart of accounts",
			Self::Entries => "Entries",
			Self::Receipts => "Receipts",
		}
	}

	/// The words on the tab, the same on every width, short enough for four
	/// to fit in 320 points.
	fn short(self) -> &'static str {
		match self {
			Self::TrialBalance => "Overview",
			Self::Chart => "Accounts",
			Self::Entries => "Entries",
			Self::Receipts => "Receipts",
		}
	}

	fn target(self, entity_id: &str) -> Route {
		match self {
			Self::TrialBalance => Books::new(entity_id).into(),
			Self::Chart => {
				Books {
					view: Some("chart".into()),
					..Books::new(entity_id)
				}
				.into()
			}
			Self::Entries => Journals::new(entity_id).into(),
			Self::Receipts => Receipts::new(entity_id).into(),
		}
	}
}

fn segments(navigation: &Navigation, entity_id: &str, current: Segment, compact: bool) -> Element {
	View()
		.role(Role::Group)
		.aria_label("Books views")
		.test_id("books-segments")
		.class("flex-row items-center gap-2")
		.class(if compact {
			"w-full justify-between"
		} else {
			"flex-wrap"
		})
		.children(Segment::ALL.map(|segment| {
			let label = segment.short();
			let navigation = navigation.clone();
			let target = segment.target(entity_id);
			chip(label, segment.label().to_owned(), segment == current, None)
				.class(if compact { "flex-1" } else { "" })
				.on_press(move || {
					if navigation.current() != target {
						navigation.replace(target.clone());
					}
				})
		}))
}

/// The one action every Books view leads with: start a book entry.
pub(crate) fn new_entry(navigation: &Navigation, entity_id: &str, filled: bool) -> Element {
	if crate::services::books::access(entity_id).is_err() {
		return View();
	}
	let variant = if filled {
		ButtonVariant::Primary
	} else {
		ButtonVariant::Secondary
	};
	let ink = if filled {
		components::button(variant, 61, OPENBUDGET).outlined(crate::theme::PRIMARY_OUTLINE)
	} else {
		components::button(variant, 61, OPENBUDGET).outlined(crate::theme::SECONDARY_OUTLINE)
	};
	let navigation = navigation.clone();
	let target = JournalNew {
		entity_id: entity_id.to_owned(),
	};
	let mut pressable = Pressable("New entry")
		.test_id("books-new-entry")
		.class(
			"relative min-h-11 shrink-0 flex-row items-center justify-center gap-1.5 px-3.5 \
			 py-1.5",
		)
		.class(tone_class("text", ink.content_tone()));
	if filled {
		pressable = pressable.child(crate::components::sketch::primary_shadow());
	}
	crate::components::sketch::drawn_control(
		pressable,
		&ink,
		FocusIndicator::WhileFocusVisible,
		"New entry",
	)
	.child(Icon::Add.draw("size-4", ink.content_tone()))
	.child(Text("New entry").class(BODY).class("text-sm font-bold"))
	.on_press(move || navigation.navigate(target.clone()))
}

/// The top of a Books view. `tools` sit beside the segments on a wide
/// window and under the title on a phone (the as-of date, a search).
/// `current` is `None` where the budget keeps no books: then there is
/// nothing to switch between and nothing to add.
pub(crate) fn header(
	navigation: &Navigation,
	entity_id: &str,
	current: Option<Segment>,
	tools: Option<Element>,
) -> Element {
	header_with(navigation, entity_id, current, tools, true)
}

/// [`header`] beside an open entry, whose own action leads: New entry then
/// steps back to an outline.
pub(crate) fn header_beside_entry(
	navigation: &Navigation,
	entity_id: &str,
	current: Option<Segment>,
	tools: Option<Element>,
) -> Element {
	header_with(navigation, entity_id, current, tools, false)
}

/// The header of a Books page under a sheet, or beside an entry, that
/// holds the reader's focus: as [`header_beside_entry`], without taking
/// focus on arrival.
pub(crate) fn header_under_sheet(
	navigation: &Navigation,
	entity_id: &str,
	current: Option<Segment>,
	tools: Option<Element>,
) -> Element {
	let heading = calm::with_squiggle(
		Heading(1, "Books")
			.class(DISPLAY)
			.class("text-3xl")
			.class(LARGE_LEADING),
		crate::theme::TEAL,
	);
	layout(navigation, entity_id, current, tools, false, heading)
}

fn header_with(
	navigation: &Navigation,
	entity_id: &str,
	current: Option<Segment>,
	tools: Option<Element>,
	filled: bool,
) -> Element {
	let heading = calm::with_squiggle(
		Heading(1, "Books")
			.class(DISPLAY)
			.class("text-3xl")
			.class(LARGE_LEADING)
			.focus_on(calm::on_arrival("Books", FocusRequest::new())),
		crate::theme::TEAL,
	);
	layout(navigation, entity_id, current, tools, filled, heading)
}

fn layout(
	navigation: &Navigation,
	entity_id: &str,
	current: Option<Segment>,
	tools: Option<Element>,
	filled: bool,
	heading: Element,
) -> Element {
	if navigation::table_width() {
		if current == Some(Segment::Entries) {
			return View()
				.class("w-full gap-3")
				.child(
					View()
						.class("w-full flex-row flex-wrap items-center justify-between gap-x-6 gap-y-3")
						.child(
							View()
								.class("min-w-0 flex-row flex-wrap items-center gap-x-6 gap-y-2")
								.child(heading)
								.children(
									current.map(|current| segments(navigation, entity_id, current, false)),
								),
						)
						.children(current.map(|_| new_entry(navigation, entity_id, filled))),
				)
				.children(tools);
		}
		return View()
			.class("w-full flex-row flex-wrap items-center justify-between gap-x-6 gap-y-3")
			.child(
				View()
					.class("min-w-0 flex-row flex-wrap items-center gap-x-6 gap-y-2")
					.child(heading)
					.children(
						current.map(|current| segments(navigation, entity_id, current, false)),
					),
			)
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-x-4 gap-y-2")
					.children(tools)
					.children(current.map(|_| new_entry(navigation, entity_id, filled))),
			);
	}
	View()
		.class("w-full gap-2.5")
		.child(back_to_more(navigation, entity_id))
		.child(
			View()
				.class("w-full flex-row items-center justify-between gap-3")
				.child(heading)
				.children(current.map(|_| new_entry(navigation, entity_id, filled))),
		)
		.children(current.map(|current| segments(navigation, entity_id, current, true)))
		.children(tools)
}

/// Mobile sub-tabs now live cleanly in the header above the content so they
/// never stack on top of the phone's bottom tab bar or collide with Jot.
pub(crate) fn foot(
	_navigation: &Navigation,
	_entity_id: &str,
	_current: Option<Segment>,
) -> Option<Element> {
	None
}
