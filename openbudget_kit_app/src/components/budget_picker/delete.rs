//! Deleting a budget for good, from the list of budgets.
//!
//! Only budgets the signed-in person owns are offered. The confirmation is
//! [`budget_delete::form`], the same one the budget's Settings show.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::BudgetDeletionRefusal;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::BudgetsState;
use super::load;
use crate::components::budget_delete;
use crate::components::calm;
use crate::remember_keyed;
use crate::routes::Navigation;
use crate::services::session;
use crate::services::tasks;

/// The budget being deleted and what was typed for it.
#[derive(Clone, PartialEq)]
struct Chosen {
	id: String,
	name: String,
	typed: String,
}

#[derive(Clone, Default, PartialEq)]
struct Panel {
	open: bool,
	chosen: Option<Chosen>,
	busy: bool,
	error: Option<&'static str>,
	notice: Option<String>,
}

pub(super) fn panel(
	session: &session::Session,
	navigation: &Navigation,
	budgets: RwSignal<BudgetsState>,
) -> Element {
	let generation = session.generation();
	let panel = remember_keyed(&("delete-budget", generation), Panel::default);
	let current = panel.get();
	let mut view = View().class("gap-2").child(
		calm::action(En.account_life_budget_delete_open())
			.class("self-start")
			.aria_expanded(current.open)
			.on_press(move || {
				panel.update(|panel| {
					panel.open = !panel.open;
					panel.chosen = None;
					panel.error = None;
				})
			}),
	);
	if let Some(notice) = current.notice.clone() {
		view = view.child(Status(notice).class("text-base"));
	}
	if !current.open {
		return view;
	}
	view = view.child(
		Text(En.account_life_budget_delete_intro())
			.class("text-base")
			.class(crate::theme::TEXT_INK_2),
	);
	if let Some(chosen) = current.chosen.clone() {
		return view.child(confirm(session, navigation, budgets, panel, &current, chosen));
	}
	let owned: Vec<(String, String)> = match budgets.get() {
		BudgetsState::Ready(list) => {
			list.into_iter()
				.filter(|budget| session.is_account(&budget.owner_id))
				.filter_map(|budget| Some((budget.id?, budget.name)))
				.collect()
		}
		_ => Vec::new(),
	};
	if owned.is_empty() {
		return view.child(Text(En.account_life_budget_delete_none()).class("text-base"));
	}
	view.child(
		View()
			.role(Role::List)
			.aria_label(En.account_life_budget_delete_open())
			.class("gap-1")
			.children(owned.into_iter().map(|(id, name)| {
				View().role(Role::ListItem).child(
					calm::action(En.account_life_budget_delete_choose(&name))
						.class("self-start")
						.on_press(move || {
							panel.update(|panel| {
								panel.chosen = Some(Chosen {
									id: id.clone(),
									name: name.clone(),
									typed: String::new(),
								});
								panel.error = None;
								panel.notice = None;
							})
						}),
				)
			})),
	)
}

fn confirm(
	session: &session::Session,
	navigation: &Navigation,
	budgets: RwSignal<BudgetsState>,
	panel: RwSignal<Panel>,
	current: &Panel,
	chosen: Chosen,
) -> Element {
	let generation = session.generation();
	let delete = {
		let session = session.clone();
		let navigation = navigation.clone();
		move || {
			let now = panel.get_untracked();
			let Some(chosen) = now.chosen.filter(|_| !now.busy) else {
				return;
			};
			if chosen.typed != chosen.name {
				return;
			}
			panel.update(|panel| {
				panel.busy = true;
				panel.error = None;
			});
			let session = session.clone();
			let navigation = navigation.clone();
			tasks::spawn(async move {
				let (id, typed) = (chosen.id.clone(), chosen.typed.clone());
				let result = session
					.request(|client, token| {
						let (id, typed) = (id.clone(), typed.clone());
						async move { client.delete_entity(&token, &id, &typed).await }
					})
					.await;
				if session.generation() != generation {
					return;
				}
				let refusal = result.as_ref().err().map(budget_delete::refusal);
				let gone = matches!(refusal, None | Some(BudgetDeletionRefusal::Gone));
				panel.try_update(|panel| {
					panel.busy = false;
					match refusal {
						None => {
							panel.chosen = None;
							panel.open = false;
							panel.notice = Some(En.account_life_budget_deleted(&chosen.name));
						}
						Some(BudgetDeletionRefusal::Gone) => {
							panel.chosen = None;
							panel.open = false;
							panel.notice = Some(En.account_life_budget_gone().to_owned());
						}
						Some(refusal) => panel.error = Some(budget_delete::refusal_text(refusal)),
					}
				});
				if gone {
					session.forget_entity(&chosen.id);
					load(session, navigation, budgets, false);
				}
			});
		}
	};
	budget_delete::form(
		&chosen.name,
		&chosen.typed,
		current.busy,
		current.error.map(|error| Alert(error).class("text-base")),
		move |text| {
			panel.update(|panel| {
				if let Some(chosen) = panel.chosen.as_mut() {
					chosen.typed = text;
				}
				panel.error = None;
			})
		},
		delete,
		move || {
			panel.update(|panel| {
				panel.chosen = None;
				panel.error = None;
			})
		},
	)
}

/// Deleting the whole account. Where the server lets people do it
/// themselves, the way to its page, which sits under a budget; elsewhere,
/// or with no budget to open it under, the request to support.
pub(super) fn account(
	session: &session::Session,
	navigation: &Navigation,
	budgets: RwSignal<BudgetsState>,
) -> Element {
	let under = match budgets.get() {
		BudgetsState::Ready(list) => list.into_iter().find_map(|budget| budget.id),
		_ => None,
	};
	let (true, Some(entity_id)) = (session.self_serve_deletion(), under) else {
		return crate::components::account_deletion::request_quiet(session);
	};
	let navigation = navigation.clone();
	let route = crate::routes::DeleteAccount::new(entity_id);
	calm::action(En.account_life_delete_entry())
		.class("self-start")
		.on_press(move || navigation.navigate(route.clone()))
}
