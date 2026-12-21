//! Budget templates: save the month on show as a named set of assigned
//! amounts, then apply one to any month, or delete it.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::BudgetMonth;
use openbudget_api::BudgetTemplate;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::Depth;
use super::MonthWrite;
use super::Read;
use super::month_name;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::calm_forms::submits;
use crate::components::plan_money::Money;
use crate::components::sketch;
use crate::remember_keyed;
use crate::services::live;
use crate::services::live::Area;
use crate::services::live::Update as LiveUpdate;
use crate::services::tasks;
use crate::theme::TEXT_INK_2;

type List = Read<std::sync::Arc<Vec<BudgetTemplate>>>;

fn list_state(depth: &Depth, entity: &str) -> RwSignal<List> {
	remember_keyed(
		&(depth.session.generation(), entity, "plan-templates"),
		List::default,
	)
}

/// Reads the budget's templates into `state`. A list already shown stays
/// in place while it is read again, and stays if that read fails.
fn load(depth: &Depth, entity: &str, state: RwSignal<List>) {
	let shown = matches!(state.get_untracked(), Read::Done(_));
	if !shown {
		state.set(Read::Reading);
	}
	let session = depth.session.clone();
	let entity = entity.to_owned();
	tasks::spawn(async move {
		let result = session
			.request(move |client, token| {
				let entity = entity.clone();
				async move { client.list_budget_templates(&token, &entity).await }
			})
			.await;
		let _ = state.try_set(match result {
			Ok(rows) => Read::Done(std::sync::Arc::new(rows)),
			Err(_) if shown => return,
			Err(_) => Read::Failed,
		});
	});
}

/// A template write that answers with nothing the month needs: saving or
/// deleting. The list is read again after it.
#[derive(Clone)]
enum ListWrite {
	Save { month: i32, name: String },
	Delete { template: String },
}

fn write(
	depth: &Depth,
	entity: &str,
	state: RwSignal<List>,
	change: ListWrite,
	done: String,
	failed: String,
) {
	if depth.busy.get_untracked() {
		return;
	}
	depth.busy.set(true);
	depth.error.set(String::new());
	let action = depth.clone();
	let entity = entity.to_owned();
	tasks::spawn(async move {
		let sent = entity.clone();
		let result = action
			.session
			.request(move |client, token| {
				let (entity, change) = (sent.clone(), change.clone());
				async move {
					match change {
						ListWrite::Save { month, name } => {
							client
								.save_budget_template(&token, &entity, month, &name)
								.await
								.map(drop)
						}
						ListWrite::Delete { template } => {
							client.delete_budget_template(&token, &template).await
						}
					}
				}
			})
			.await;
		if action.busy.try_get_untracked().is_none() {
			return;
		}
		action.busy.set(false);
		match result {
			Ok(()) => {
				action.notice.set(done);
				load(&action, &entity, state);
			}
			Err(_) => action.error.set(failed),
		}
	});
}

pub(super) fn sheet(depth: &Depth, month: &BudgetMonth, money: &Money) -> Element {
	let entity = month.entity_id.clone();
	let state = list_state(depth, &entity);
	if matches!(state.get_untracked(), Read::Unread) {
		load(depth, &entity, state);
	}
	let draft = remember_keyed(
		&(depth.session.generation(), &entity, "plan-template-name"),
		String::new,
	);
	let busy = depth.busy.get();
	let name = draft.get().trim().to_owned();
	// Another device or member changed the plan: read the list again, unless
	// a name is being typed or a write is running, which wait and say so.
	let newer = live::observe(&entity, "plan-templates", Area::Plan, busy || !name.is_empty());
	if newer == LiveUpdate::Refresh {
		load(depth, &entity, state);
	}
	let reason = if name.is_empty() {
		Some(En.plan_template_name_needed().to_owned())
	} else if busy {
		Some(En.plan_write_waiting().to_owned())
	} else {
		None
	};
	let save = {
		let depth = depth.clone();
		let entity = entity.clone();
		let shown = month.month;
		let ready = reason.is_none();
		let name = name.clone();
		std::sync::Arc::new(move || {
			if ready {
				draft.set(String::new());
				write(
					&depth,
					&entity,
					state,
					ListWrite::Save {
						month: shown,
						name: name.clone(),
					},
					En.plan_template_saved(&name),
					En.plan_template_save_failed().into(),
				);
			}
		})
	};
	let field = submits(
		TextInput()
			.placeholder(En.plan_template_name_example())
			.value(draft.get())
			.on_change(move |text| draft.set(text.to_owned())),
		{
			let save = save.clone();
			move || save()
		},
	);
	let apply_reason = depth.blocked(money);
	let month_label = month_name(month.month);
	let list = match state.get() {
		Read::Unread | Read::Reading => calm::status(En.plan_templates_loading()),
		Read::Failed => {
			let depth = depth.clone();
			let entity = entity.clone();
			calm::error_retry(En.plan_templates_failed(), move || {
				load(&depth, &entity, state)
			})
		}
		Read::Done(rows) if rows.is_empty() => Text(En.plan_templates_empty()).class("text-sm"),
		Read::Done(rows) => {
			View()
				.role(Role::List)
				.aria_label(En.plan_templates_title())
				.test_id("plan-templates")
				.children(rows.iter().map(|template| {
					let apply = depth.clone();
					let remove = depth.clone();
					let (id, name) = (template.id.clone(), template.name.clone());
					let delete_id = id.clone();
					let shown = month.month;
					let applied = En.plan_template_applied(&name, &month_label);
					let deleted = En.plan_template_deleted(&name);
					let entity = entity.clone();
					View()
						.role(Role::ListItem)
						.class("relative min-h-11 flex-row flex-wrap items-center gap-2 py-1")
						.child(calm::row_rule(calm::Rule::Light))
						.child(Text(name.clone()).class("min-w-0 flex-1 text-base font-semibold"))
						.child(
							calm::action(En.plan_template_apply())
								.aria_label(En.plan_template_apply_named(&name, &month_label))
								.unavailable(apply_reason.clone())
								.on_press(move || {
									apply.replace(
										MonthWrite::Apply {
											template: id.clone(),
											month: shown,
										},
										applied.clone(),
										En.plan_template_apply_failed().into(),
									);
								}),
						)
						.child(
							calm::action(En.plan_template_delete())
								.aria_label(En.plan_template_delete_named(&name))
								.unavailable(busy.then(|| En.plan_write_waiting()))
								.on_press(move || {
									write(
										&remove,
										&entity,
										state,
										ListWrite::Delete {
											template: delete_id.clone(),
										},
										deleted.clone(),
										En.plan_template_delete_failed().into(),
									);
								}),
						)
				}))
		}
	};
	View()
		.class("gap-3")
		.child(
			Text(En.plan_templates_body())
				.class("text-sm")
				.class(TEXT_INK_2),
		)
		.child(sketch::labeled_editor(En.plan_template_name(), field, 67))
		.child(calm::primary_with_reason(
			sketch::SketchPrimary(En.plan_template_save())
				.test_id("plan-template-save")
				.on_press(move || save()),
			reason,
		))
		.children(depth.notice())
		.children(newer.notice())
		.child(calm::rule(calm::Rule::Light))
		.child(list)
}
