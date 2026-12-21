//! Deleting a budget for good, from the list of budgets.
//!
//! Only budgets the signed-in person owns are offered. The budget's name
//! must be typed exactly, as the server also checks, and the server's
//! refusals are shown in plain words.

use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::BudgetDeletionRefusal;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::BudgetsState;
use super::load;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::labeled_editor;
use crate::remember_keyed;
use crate::routes::Navigation;
use crate::services::session;
use crate::services::session::SessionError;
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
	let field = TextInput()
		.keyboard(Keyboard::Text)
		.value(chosen.typed.clone())
		.on_change(move |text| {
			let text = text.to_owned();
			panel.update(|panel| {
				if let Some(chosen) = panel.chosen.as_mut() {
					chosen.typed = text;
				}
				panel.error = None;
			});
		});
	let reason = if current.busy {
		Some(En.account_life_budget_deleting())
	} else if chosen.typed != chosen.name {
		Some(En.account_life_budget_name_needed())
	} else {
		None
	};
	let delete = {
		let session = session.clone();
		let navigation = navigation.clone();
		let chosen = chosen.clone();
		move || {
			if panel.get_untracked().busy {
				return;
			}
			panel.update(|panel| {
				panel.busy = true;
				panel.error = None;
			});
			let session = session.clone();
			let navigation = navigation.clone();
			let chosen = chosen.clone();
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
				let refusal = match &result {
					Ok(()) => None,
					Err(SessionError::Request(error)) => Some(BudgetDeletionRefusal::of(error)),
					Err(_) => Some(BudgetDeletionRefusal::Other),
				};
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
						Some(refusal) => {
							panel.error = Some(match refusal {
								BudgetDeletionRefusal::NameMismatch => {
									En.account_life_budget_name_mismatch()
								}
								BudgetDeletionRefusal::NotOwner => En.account_life_budget_not_owner(),
								BudgetDeletionRefusal::Gone | BudgetDeletionRefusal::Other => {
									En.account_life_budget_delete_failed()
								}
							});
						}
					}
				});
				if gone {
					session.forget_entity(&chosen.id);
					load(session, navigation, budgets, false);
				}
			});
		}
	};
	View()
		.role(Role::Group)
		.aria_label(En.account_life_budget_delete_title(&chosen.name))
		.class("w-full gap-3 rounded-lg p-3")
		.class(crate::theme::BG_MIST)
		.child(
			Text(En.account_life_budget_delete_title(&chosen.name))
				.class("text-lg font-semibold"),
		)
		.child(Text(En.account_life_budget_delete_body()).class("text-base"))
		.child(labeled_editor(
			&En.account_life_budget_name_label(&chosen.name),
			field,
			29,
		))
		.children(current.error.map(|error| Alert(error).class("text-base")))
		.child(
			View()
				.class("flex-row flex-wrap items-center gap-3")
				.child(calm::primary_with_reason(
					SketchPrimary(En.account_life_budget_delete_confirm())
						.class("min-[600px]:w-auto")
						.on_press(delete),
					reason.map(str::to_owned),
				))
				.child(
					calm::action(En.account_life_budget_keep())
						.unavailable(current.busy.then_some(En.account_life_budget_deleting()))
						.on_press(move || {
							panel.update(|panel| {
								panel.chosen = None;
								panel.error = None;
							})
						}),
				),
		)
}
