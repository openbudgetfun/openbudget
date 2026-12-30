//! The way in: how many letters wait, said only when some do.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::budget_picker::worth::Read;
use crate::components::budget_picker::worth::read_at;
use crate::components::ledger_icons::Icon;
use crate::routes::Navigation;
use crate::routes::Post;
use crate::services::live::Area;
use crate::services::live::stamp;
use crate::services::session::Session;
use crate::theme::*;

#[cfg(test)]
thread_local! {
	/// Tests opt in to the count: the fakes of other screens' tests answer
	/// each request in turn.
	pub(crate) static COUNTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// How many letters wait in this budget. `None` while it is not known, and
/// when there are none.
pub(crate) fn waiting(session: &Session, entity_id: &str) -> Option<i64> {
	#[cfg(test)]
	if !COUNTS.get() {
		return None;
	}
	let id = entity_id.to_owned();
	let (count, _) = read_at(
		("post-waiting", entity_id),
		session,
		stamp(entity_id, Area::Register),
		async move |client, token| client.count_unsorted_payments(&token, &id).await,
	);
	match count {
		Read::Ready(count) if count.group_count > 0 => Some(count.group_count),
		_ => None,
	}
}

/// The Plan's way in: something to sort, in the sun wash of things to do.
pub(crate) fn plan_chip(navigation: &Navigation, entity_id: &str, letters: i64) -> Element {
	let label = En.post_to_sort(letters);
	navigation
		.link(Post::new(entity_id), label.clone())
		.role(Role::Link)
		.test_id("plan-post")
		.class("self-start max-w-full min-h-11 flex-row flex-wrap items-center gap-x-1.5 rounded-lg border px-2.5 py-1 min-[900px]:min-h-9")
		.class(BG_SUN_WASH)
		.class(BORDER_SUN_PEN)
		.child(Icon::Plan.draw("size-4", SUN.pen))
		.child(Text(label).class("text-sm font-semibold").class(TEXT_INK))
		.child(Icon::ArrowRight.draw("size-4", SUN.pen))
}
