//! Deleting a budget for good: the one confirmation form and the one way of
//! saying the server's answer, shared by the budget's Settings and the list
//! of budgets.
//!
//! The budget's name must be typed exactly, as the server also checks. The
//! server's refusals are said in the app's own words.

use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::BudgetDeletionRefusal;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::sketch::SketchButton;
use crate::components::sketch::labeled_editor;
use crate::services::session::SessionError;

/// Why a deletion failed, sorted from the request's error.
pub(crate) fn refusal(error: &SessionError) -> BudgetDeletionRefusal {
	match error {
		SessionError::Request(error) => BudgetDeletionRefusal::of(error),
		_ => BudgetDeletionRefusal::Other,
	}
}

/// What the person is told for a refusal.
pub(crate) fn refusal_text(refusal: BudgetDeletionRefusal) -> &'static str {
	match refusal {
		BudgetDeletionRefusal::NameMismatch => En.budget_delete_mismatch(),
		BudgetDeletionRefusal::NotOwner => En.budget_delete_owner(),
		BudgetDeletionRefusal::Gone => En.account_life_budget_gone(),
		BudgetDeletionRefusal::Other => En.budget_delete_failed(),
	}
}

/// The confirmation for deleting the budget called `name`: what goes, the
/// name to type, the error if any, and the two choices. `typed` is the
/// field's text; `busy` while the request runs.
pub(crate) fn form(
	name: &str,
	typed: &str,
	busy: bool,
	error: Option<Element>,
	on_type: impl Fn(String) + Send + Sync + 'static,
	on_delete: impl Fn() + Send + Sync + 'static,
	on_keep: impl Fn() + Send + Sync + 'static,
) -> Element {
	let field = TextInput()
		.keyboard(Keyboard::Text)
		.value(typed.to_owned())
		.placeholder(name.to_owned())
		.on_change(move |text| on_type(text.to_owned()));
	let reason = if busy {
		Some(En.budget_deleting().to_owned())
	} else if typed != name {
		Some(En.budget_delete_field(name))
	} else {
		None
	};
	let delete = SketchButton(if busy {
		En.budget_deleting()
	} else {
		En.budget_delete_confirm()
	})
	.class("min-[600px]:w-auto")
	.unavailable(reason)
	.on_press(on_delete);
	View()
		.role(Role::Group)
		.aria_label(En.account_life_budget_delete_choose(name))
		.class("w-full gap-3 rounded-lg p-3")
		.class(crate::theme::BG_MIST)
		.child(Text(En.budget_delete_warning(name)).class("text-base"))
		.child(labeled_editor(&En.budget_delete_field(name), field, 48))
		.children(error)
		.child(
			View()
				.class("flex-row flex-wrap items-center gap-3")
				.child(delete)
				.child(
					calm::action(En.budget_delete_keep())
						.unavailable(busy.then_some(En.budget_deleting()))
						.on_press(on_keep),
				),
		)
}
