//! Plan catalogue changes, using the same group and category IDs as the ledger.

use leptoskit::native::EventOutcome;
use leptoskit::native::KeyPress;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::format_minor_units;
use openbudget_messages::En;
use openbudget_messages::Messages;
use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use crate::components::number_field;
use openbudget_money::Sign;
use crate::components::tax::coding;
use openbudget_api::BudgetMonth;
use openbudget_api::Category;
use openbudget_api::Client;
use openbudget_api::CreateEnvelope;
use openbudget_api::EnvelopeGoalKind;
use openbudget_api::EnvelopeMonth;
use openbudget_api::Error;
use openbudget_api::TransactionQuery;
use openbudget_api::UpdateEnvelope;

use crate::components::balances::budget_amount;
use crate::components::calm;
use crate::components::calm_forms::submits;
use crate::components::ledger_layout;
use crate::components::plan_inspector;
use crate::components::plan_money::find_row;
use crate::components::plan_table::Selection;
use crate::components::plan_table::{self};
use crate::components::sketch;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::DISPLAY;

#[derive(Clone)]
enum Command {
	AddGroup(String),
	RenameGroup(String, String),
	/// Only a group with no categories left can go.
	DeleteGroup(String),
	AddCategory(String, String),
	RenameCategory(String, String),
	HideCategory(String, bool),
	Reorder(String, Vec<String>),
	MoveCategory(String, String),
	Target(String, EnvelopeGoalKind, i64, Option<String>),
	RemoveTarget(String),
	DeleteCategory(String, Option<String>),
	/// A category's note; an empty one removes it.
	Note(String, String),
	/// Every group of the budget, hidden ones included, in their new order.
	ReorderGroups(Vec<String>),
}

impl Command {
	async fn send(&self, client: Client, token: &str, entity: &str) -> Result<(), Error> {
		match self {
			Self::AddGroup(name) => client.create_category(token, entity, name).await.map(drop),
			Self::RenameGroup(id, name) => {
				client
					.update_category(token, id, Some(name), None)
					.await
					.map(drop)
			}
			Self::DeleteGroup(id) => client.delete_category(token, id).await,
			Self::AddCategory(group, name) => {
				client
					.create_envelope(
						token,
						&CreateEnvelope {
							category_id: group,
							name,
							note: None,
							tax_category_code: None,
						},
					)
					.await
					.map(drop)
			}
			Self::RenameCategory(id, name) => {
				let mut input = UpdateEnvelope::new(id);
				input.name = Some(name);
				client.update_envelope(token, &input).await.map(drop)
			}
			Self::HideCategory(id, hidden) => {
				let mut input = UpdateEnvelope::new(id);
				input.is_hidden = Some(*hidden);
				client.update_envelope(token, &input).await.map(drop)
			}
			Self::Reorder(group, ids) => {
				let ids: Vec<_> = ids.iter().map(String::as_str).collect();
				client.reorder_envelopes(token, group, &ids).await.map(drop)
			}
			Self::MoveCategory(id, group) => {
				let mut input = UpdateEnvelope::new(id);
				input.category_id = Some(group);
				client.update_envelope(token, &input).await.map(drop)
			}
			Self::Target(id, kind, minor, date) => {
				client
					.upsert_envelope_goal(token, id, *kind, *minor, date.as_deref())
					.await
					.map(drop)
			}
			Self::RemoveTarget(id) => client.delete_envelope_goal(token, id).await,
			Self::DeleteCategory(id, to) => client.delete_envelope(token, id, to.as_deref()).await,
			Self::Note(id, note) => {
				let mut input = UpdateEnvelope::new(id);
				input.note = Some(note);
				client.update_envelope(token, &input).await.map(drop)
			}
			Self::ReorderGroups(ids) => {
				let ids: Vec<_> = ids.iter().map(String::as_str).collect();
				client
					.reorder_categories(token, entity, &ids)
					.await
					.map(drop)
			}
		}
	}
}

#[derive(Clone)]
pub(crate) struct Structure {
	session: Session,
	selection: Selection,
	snapshot: RwSignal<Option<BudgetMonth>>,
	busy: RwSignal<bool>,
	error: RwSignal<String>,
	notice: RwSignal<String>,
}

impl Structure {
	pub(crate) fn new(
		session: &Session,
		selection: &Selection,
		snapshot: RwSignal<Option<BudgetMonth>>,
	) -> Self {
		let key = (session.generation(), &selection.route.entity_id);
		Self {
			session: session.clone(),
			selection: selection.clone(),
			snapshot,
			busy: remember_keyed(&key, || false),
			error: remember_keyed(&key, String::new),
			notice: remember_keyed(&key, String::new),
		}
	}

	fn submit(&self, command: Command, label: String) {
		if self.busy.get_untracked() {
			return;
		}
		let Some(snapshot) = self.snapshot.get_untracked() else {
			return;
		};
		self.busy.set(true);
		self.error.set(String::new());
		let action = self.clone();
		tasks::spawn(async move {
			let entity = snapshot.entity_id.clone();
			let result = action
				.session
				.request(move |client, token| {
					let (entity, command) = (entity.clone(), command.clone());
					async move { command.send(client, &token, &entity).await }
				})
				.await;
			if action.busy.try_get_untracked().is_none() {
				return;
			}
			if result.is_err() {
				action.error.set(
					"Could not save the category change. Your entry is kept. Try again.".into(),
				);
				action.busy.set(false);
				return;
			}
			let entity = snapshot.entity_id;
			let month = snapshot.month;
			let refreshed = action
				.session
				.request(move |client, token| {
					let entity = entity.clone();
					async move { client.budget_month(&token, &entity, month).await }
				})
				.await;
			if action.busy.try_get_untracked().is_none() {
				return;
			}
			action.busy.set(false);
			match refreshed {
				Ok(refreshed) => {
					action.snapshot.try_update(|snapshot| {
						if snapshot.as_ref().is_some_and(|seen| {
							seen.month == refreshed.month && seen.entity_id == refreshed.entity_id
						}) {
							*snapshot = Some(refreshed);
						}
					});
					action.notice.set(label);
				}
				Err(_) => {
					action.notice.set(format!(
						"{label} Could not refresh the plan. Reopen this month to see it."
					))
				}
			}
			if action.selection.navigation.current() == action.selection.route.clone().into() {
				action.selection.close_sheet();
			}
		});
	}

	pub(crate) fn notice(&self) -> Option<Element> {
		let notice = self.notice.get();
		(!notice.is_empty()).then(|| Text(notice).role(Role::Status).class("text-sm"))
	}

	pub(crate) fn sheet(
		&self,
		month: &BudgetMonth,
		kind: &str,
		id: Option<&str>,
	) -> Option<Element> {
		let taken: Vec<String> = month
			.categories
			.iter()
			.map(|group| group.name.clone())
			.chain(month.envelopes.iter().map(|row| row.envelope.name.clone()))
			.collect();
		let close = self.selection.clone();
		let (title, controls) = match kind {
			"new-group" => {
				(
					"Add a group".into(),
					View()
						.class("gap-8")
						.child(self.name(
							&month.entity_id,
							"",
							"Group name",
							"Add group",
							&taken,
							Command::AddGroup,
						))
						.children(groups_so_far(month)),
				)
			}
			"hidden" => {
				let rows = month
					.envelopes
					.iter()
					.filter(|row| row.envelope.is_hidden)
					.filter_map(|row| {
						let id = row.envelope.id.clone()?;
						let action = self.clone();
						let name = row.envelope.name.clone();
						Some(calm::action(format!("Show {name}")).on_press(move || {
							action.submit(
								Command::HideCategory(id.clone(), false),
								format!("Showing {name}."),
							);
						}))
					});
				("Hidden categories".into(), View().children(rows))
			}
			"group" | "new-category" | "rename-group" => {
				let group = month
					.categories
					.iter()
					.find(|group| group.id.as_deref() == id)?;
				let id = group.id.as_deref()?;
				match kind {
					"new-category" => {
						let group = id.to_owned();
						(
							format!(
								"Add a category to {}",
								month
									.categories
									.iter()
									.find(|item| item.id.as_deref() == Some(id))?
									.name
							),
							self.name(id, "", "Category name", "Add category", &taken, move |name| {
								Command::AddCategory(group.clone(), name)
							}),
						)
					}
					"rename-group" => {
						let key = id.to_owned();
						(
							"Rename group".into(),
							self.name(id, &group.name, "Group name", "Save name", &taken, move |name| {
								Command::RenameGroup(key.clone(), name)
							}),
						)
					}
					_ => (group.name.clone(), self.group(month, group)),
				}
			}
			"manage" | "rename-category" | "target" | "delete-category" | "change-group"
			| "note" => {
				let row = find_row(month, id?)?;
				let id = row.envelope.id.as_deref()?;
				match kind {
					"rename-category" => {
						let key = id.to_owned();
						(
							"Rename category".into(),
							self.name(
								id,
								&row.envelope.name,
								"Category name",
								"Save name",
								&taken,
								move |name| Command::RenameCategory(key.clone(), name),
							),
						)
					}
					"target" => ("Target".into(), self.target(month, row)),
					"note" => (En.plan_note_title(&row.envelope.name), self.note(row)),
					"delete-category" => {
						(
							format!("Delete {}", row.envelope.name),
							self.delete(month, row),
						)
					}
					"change-group" => {
						(
							"Move to another group".into(),
							self.other_groups(month, row),
						)
					}
					_ => (row.envelope.name.clone(), self.manage(month, row)),
				}
			}
			_ => return None,
		};
		let error = self.error.get();
		let header = View()
			.class("flex-row items-center justify-between gap-2")
			.child(
				Heading(2, title.clone())
					.class(DISPLAY)
					.class("min-w-0 flex-1").class(crate::theme::SHEET_TITLE),
			)
			.child(plan_inspector::close_button("Close", move || {
				close.close_sheet()
			}));
		let contents = View()
			.class("gap-2")
			.children(
				self.busy
					.get()
					.then(|| Text("Saving change…").role(Role::Status)),
			)
			.children((!error.is_empty()).then(|| Text(error).role(Role::Alert)))
			.child(controls);
		let close = self.selection.clone();
		let parts = ledger_layout::Parts::new(plan_inspector::pane(contents)).header(header);
		// A name or a target is typed: the field sits near the top of a tall
		// sheet, clear of the keyboard.
		let sheet = if matches!(
			kind,
			"new-group" | "new-category" | "rename-group" | "rename-category" | "target" | "note"
		) {
			plan_inspector::tall_sheet
		} else {
			plan_inspector::sheet
		};
		Some(sheet(&title, parts, move || close.close_sheet()))
	}

	fn menu(&self, label: &str, kind: &'static str, id: &str) -> Element {
		let selection = self.selection.clone();
		let id = id.to_owned();
		let error = self.error;
		calm::action(label).on_press(move || {
			error.set(String::new());
			selection.open_sheet(kind, Some(&id));
		})
	}

	#[inline]
	fn name(
		&self,
		key: &str,
		initial: &str,
		label: &str,
		button: &str,
		taken: &[String],
		command: impl Fn(String) -> Command + Send + Sync + 'static,
	) -> Element {
		self.name_inner(key, initial, label, button, taken, Box::new(command))
	}

	#[inline(never)]
	fn name_inner(
		&self,
		key: &str,
		initial: &str,
		label: &str,
		button: &str,
		taken: &[String],
		command: Box<dyn Fn(String) -> Command + Send + Sync>,
	) -> Element {
		let draft = remember_keyed(&(key, &self.selection.route.sheet), || initial.to_owned());
		let name = draft.get().trim().to_owned();
		let reason = name
			.is_empty()
			.then(|| format!("Enter a {}.", label.to_lowercase()));
		let action = self.clone();
		let status = match button {
			"Add group" => format!("Added group {name}."),
			"Add category" => format!("Added {name}."),
			_ => format!("Saved the name {name}."),
		};
		let ready = reason.is_none();
		let save = std::sync::Arc::new(move || {
			if ready {
				action.submit(command(name.clone()), status.clone());
			}
		});
		let example = match label {
			"Group name" => "Name your group",
			"Category name" => "Like Groceries or Gym",
			_ => "",
		};
		View()
			.class("gap-4")
			.child(sketch::labeled_editor(
				label,
				submits(
					TextInput()
						.placeholder(example)
						.value(draft.get())
						.on_change(move |text| draft.set(text.to_owned())),
					{
						let save = save.clone();
						move || save()
					},
				),
				64,
			))
			.children(ideas(label, initial, taken, draft))
			.child(calm::primary_with_reason(
				sketch::SketchPrimary(button)
					.test_id("plan-structure-save")
					.on_press({
						let save = save.clone();
						move || save()
					}),
				reason,
			))
			.on_key(move |key| command_enter(key, &*save))
	}

}

/// The groups the budget has now, each with its categories and what the
/// month assigns them, so a new group is named beside the ones it joins.
fn groups_so_far(month: &BudgetMonth) -> Option<Element> {
	let rows: Vec<Element> = month
		.categories
		.iter()
		.filter(|group| !group.is_hidden)
		.filter_map(|group| {
			let id = group.id.as_deref()?;
			let members: Vec<&EnvelopeMonth> = month
				.envelopes
				.iter()
				.filter(|row| row.envelope.category_id == id && !row.envelope.is_hidden)
				.collect();
			let assigned = members
				.iter()
				.map(|row| row.allocated_minor)
				.fold(0_i64, i64::saturating_add);
			let count = members.len();
			let names = members
				.iter()
				.take(3)
				.map(|row| row.envelope.name.as_str())
				.collect::<Vec<_>>()
				.join(", ");
			let more = count.saturating_sub(3);
			let detail = match (count, more) {
				(0, _) => "No categories yet".to_owned(),
				(_, 0) => names,
				_ => format!("{names} and {more} more"),
			};
			let figure = budget_amount(assigned, &month.currency_code);
			let hue = crate::theme::hue_for(&group.name);
			Some(
				View()
					.role(Role::ListItem)
					.aria_label(format!("{}, {detail}, {figure} assigned", group.name))
					.class("flex-row items-center gap-3 py-2.5")
					.child(calm::row_rule(calm::Rule::Light))
					.child(
						View()
							.aria_hidden(true)
							.class("size-3 shrink-0 rounded-sm")
							.class(leptoskit_skribble::ink::tone_class("bg", hue.pen)),
					)
					.child(
						View()
							.aria_hidden(true)
							.class("min-w-0 flex-1 gap-0.5")
							.child(Text(group.name.clone()).class("text-base font-semibold"))
							.child(
								Text(detail)
									.class("text-sm")
									.class(crate::theme::TEXT_INK_2),
							),
					)
					.child(
						Text(figure)
							.aria_hidden(true)
							.class(crate::theme::FIGURES)
							.class("shrink-0 text-base"),
					),
			)
		})
		.collect();
	(!rows.is_empty()).then(|| {
		View()
			.class("gap-1")
			.child(
				Text("Your groups this month")
					.class("text-sm font-semibold")
					.class(crate::theme::TEXT_INK_2),
			)
			.child(View().role(Role::List).aria_label("Your groups").children(rows))
	})
}

/// A few common names to start from, each a chip that fills the field, for
/// a new group or category; a rename keeps its own name.
fn ideas(label: &str, initial: &str, taken: &[String], draft: RwSignal<String>) -> Option<Element> {
	let names: &[&str] = match label {
		"Group name" if initial.is_empty() => {
			&["Bills", "Everyday", "Saving", "Fun", "Home", "Subscriptions", "Kids", "Pets", "Gifts"]
		}
		"Category name" if initial.is_empty() => {
			&["Groceries", "Eating out", "Transport", "Gym", "Gifts", "Clothes", "Streaming", "Haircuts", "Pets"]
		}
		_ => return None,
	};
	// Only names the budget does not use yet, six at most.
	let names: Vec<&str> = names
		.iter()
		.copied()
		.filter(|name| !taken.iter().any(|used| used.trim().eq_ignore_ascii_case(name)))
		.take(6)
		.collect();
	if names.is_empty() {
		return None;
	}
	Some(
		View()
			.class("gap-2")
			.child(Text("Ideas").class("text-sm font-semibold"))
			.child(
				View()
					.role(Role::Group)
					.aria_label("Name ideas")
					.class("flex-row flex-wrap gap-2")
					.children(names.into_iter().map(|name| {
						let (fill, words) = crate::theme::hue_for(name).badge();
						let chosen = name.to_owned();
						Pressable(format!("Use {name}"))
							.class("min-h-11 items-center justify-center rounded-lg px-3")
							.class(leptoskit_skribble::ink::tone_class("bg", fill))
							.child(
								Text(name.to_owned())
									.class("text-sm font-semibold")
									.class(leptoskit_skribble::ink::tone_class("text", words)),
							)
							.on_press(move || draft.set(chosen.clone()))
					})),
			),
	)
}

impl Structure {
	fn group(&self, month: &BudgetMonth, group: &Category) -> Element {
		let Some(id) = group.id.as_deref() else {
			return View();
		};
		let mut view = View()
			.child(self.menu("Add a category", "new-category", id))
			.child(self.menu("Rename group", "rename-group", id));
		for (label, order) in group_moves(month, id) {
			let action = self.clone();
			let name = group.name.clone();
			view = view.child(calm::action(label).on_press(move || {
				action.submit(
					Command::ReorderGroups(order.clone()),
					En.plan_group_moved(&name),
				);
			}));
		}
		if month.envelopes.iter().any(|row| row.envelope.category_id == id) {
			return view.child(Text(En.plan_group_delete_blocked()).class("text-sm"));
		}
		let action = self.clone();
		let (id, name) = (id.to_owned(), group.name.clone());
		view.child(calm::action(En.plan_group_delete()).on_press(move || {
			action.submit(
				Command::DeleteGroup(id.clone()),
				En.plan_group_deleted(&name),
			);
		}))
	}

	/// A category's note, typed in full and saved as it reads; saving it
	/// empty removes it.
	fn note(&self, row: &EnvelopeMonth) -> Element {
		let Some(id) = row.envelope.id.clone() else {
			return View();
		};
		let draft = remember_keyed(&(&id, "plan-note"), || {
			row.envelope.note.clone().unwrap_or_default()
		});
		let text = draft.get();
		let action = self.clone();
		let name = row.envelope.name.clone();
		let save = std::sync::Arc::new(move || {
			let note = draft.get_untracked().trim().to_owned();
			let label = if note.is_empty() {
				En.plan_note_cleared(&name)
			} else {
				En.plan_note_saved(&name)
			};
			action.submit(Command::Note(id.clone(), note), label);
		});
		View()
			.class("gap-4")
			.child(sketch::labeled_editor(
				En.plan_note_heading(),
				TextArea()
					.placeholder(En.plan_note_hint())
					.class("min-h-24")
					.value(text)
					.on_change(move |value| draft.set(value.to_owned())),
				68,
			))
			.child(
				sketch::SketchPrimary(En.plan_note_save())
					.test_id("plan-note-save")
					.on_press({
						let save = save.clone();
						move || save()
					}),
			)
			.on_key(move |key| command_enter(key, &*save))
	}

	fn manage(&self, month: &BudgetMonth, row: &EnvelopeMonth) -> Element {
		let Some(id) = row.envelope.id.clone() else {
			return View();
		};
		let group = &row.envelope.category_id;
		let ids: Vec<_> = month
			.envelopes
			.iter()
			.filter(|row| row.envelope.category_id == *group)
			.filter_map(|row| row.envelope.id.clone())
			.collect();
		let action = self.clone();
		let envelope = id.clone();
		let tax = coding::control(
			&self.session,
			&self.selection.navigation,
			&month.entity_id,
			coding::Target::Envelope(id.clone(), row.envelope.tax_category_code.clone()),
			move |code| {
				action.snapshot.try_update(|month| {
					if let Some(row) = month.as_mut().and_then(|m| {
						m.envelopes
							.iter_mut()
							.find(|r| r.envelope.id.as_ref() == Some(&envelope))
					}) {
						row.envelope.tax_category_code = code;
					}
				});
				action.notice.try_set(En.tax_category_sheet_saved().into());
				if action.selection.navigation.current() == action.selection.route.clone().into() {
					action.selection.close_sheet();
				}
			},
		);
		let mut view = View()
			.child(tax)
			.child(self.menu("Rename category", "rename-category", &id))
			.child(
				self.menu(
					if row
						.envelope
						.note
						.as_deref()
						.is_some_and(|note| !note.trim().is_empty())
					{
						En.plan_note_edit()
					} else {
						En.plan_note_add()
					},
					"note",
					&id,
				),
			)
			.child(self.menu(
				if row.goal.is_some() {
					"Change target"
				} else {
					"Set a target"
				},
				"target",
				&id,
			))
			.child(self.menu("Move to another group", "change-group", &id));
		if let Some(index) = ids.iter().position(|item| item == &id) {
			for (label, next) in [
				("Move up", index.checked_sub(1)),
				("Move down", (index + 1 < ids.len()).then_some(index + 1)),
			] {
				if let Some(next) = next {
					let mut ordered = ids.clone();
					ordered.swap(index, next);
					let action = self.clone();
					let group = group.clone();
					let name = row.envelope.name.clone();
					view = view.child(calm::action(label).on_press(move || {
						action.submit(
							Command::Reorder(group.clone(), ordered.clone()),
							format!("Moved {name} in the group."),
						);
					}));
				}
			}
		}
		let action = self.clone();
		let name = row.envelope.name.clone();
		let hide = id.clone();
		view.child(calm::action("Hide category").on_press(move || {
			action.submit(
				Command::HideCategory(hide.clone(), true),
				format!("Hid {name}."),
			);
		}))
		.child(self.menu("Delete category", "delete-category", &id))
	}

	fn other_groups(&self, month: &BudgetMonth, row: &EnvelopeMonth) -> Element {
		let Some(id) = row.envelope.id.as_ref() else {
			return View();
		};
		let actions: Vec<_> = month
			.categories
			.iter()
			.filter(|group| !group.is_hidden)
			.filter_map(|group| {
				let target = group
					.id
					.as_ref()
					.filter(|target| **target != row.envelope.category_id)?
					.clone();
				let action = self.clone();
				let id = id.clone();
				let name = row.envelope.name.clone();
				let group = group.name.clone();
				Some(calm::action(group.clone()).on_press(move || {
					action.submit(
						Command::MoveCategory(id.clone(), target.clone()),
						format!("Moved {name} to {group}."),
					);
				}))
			})
			.collect();
		if actions.is_empty() {
			return Text("Add another group before moving this category.");
		}
		View().children(actions)
	}

	fn target(&self, month: &BudgetMonth, row: &EnvelopeMonth) -> Element {
		let Some(id) = row.envelope.id.clone() else {
			return View();
		};
		let decimals = currency_decimals_for_code(&month.currency_code);
		let kind = remember_keyed(&id, || {
			row.goal
				.as_ref()
				.map_or(EnvelopeGoalKind::MonthlyFunding, |goal| goal.kind)
		});
		let amount = remember_keyed(&id, || {
			row.goal.as_ref().map_or(String::new(), |goal| {
				format_minor_units(goal.amount_minor, decimals)
			})
		});
		let date = remember_keyed(&id, || {
			row.goal
				.as_ref()
				.and_then(|goal| goal.target_date.as_deref())
				.and_then(|date| date.get(..10))
				.unwrap_or_default()
				.to_owned()
		});
		let choice = kind.get();
		let minor = number_field::amount(&amount.get(), decimals, false).filter(|minor| *minor > 0);
		let valid_date = chrono::NaiveDate::parse_from_str(date.get().trim(), "%Y-%m-%d").ok();
		let reason = if minor.is_none() {
			Some("Enter an amount greater than zero.".into())
		} else if choice == EnvelopeGoalKind::TargetByDate && valid_date.is_none() {
			Some("Enter a target date, for example 2026-12-24.".into())
		} else {
			None
		};
		let action = self.clone();
		let name = row.envelope.name.clone();
		let ready = reason.is_none();
		let save = std::sync::Arc::new({
			let id = id.clone();
			move || {
				if let (true, Some(minor)) = (ready, minor) {
					let date = valid_date
						.filter(|_| choice == EnvelopeGoalKind::TargetByDate)
						.map(|date| format!("{date}T00:00:00.000Z"));
					action.submit(
						Command::Target(id.clone(), choice, minor, date),
						format!("Saved the target for {name}."),
					);
				}
			}
		});
		let label = minor.map_or_else(
			|| "Save target".into(),
			|minor| {
				format!(
					"Save target of {}",
					budget_amount(minor, &month.currency_code)
				)
			},
		);
		let options = [
			("Monthly", EnvelopeGoalKind::MonthlyFunding),
			("Save toward a total", EnvelopeGoalKind::TargetBalance),
			("By date", EnvelopeGoalKind::TargetByDate),
		];
		let mut view = View()
			.class("gap-2")
			.child(
				View()
					.role(Role::Group)
					.aria_label("Target type")
					.children(options.map(|(label, value)| {
						calm::action(label)
							.aria_pressed(choice == value)
							.on_press(move || kind.set(value))
					})),
			)
			.child(
				NumberField::of(
					&("target-amount", &id),
					Kind::money(&month.currency_code, Sign::Unsigned),
					&amount.get(),
					move |text| amount.set(text),
				)
				.field(
					"Target amount",
					sketch::NumberLook::plain(65),
					&amount.get(),
					"",
					None,
					None,
				),
			)
			.children((choice == EnvelopeGoalKind::TargetByDate).then(|| {
				sketch::labeled_editor(
					"Target date",
					TextInput()
						.placeholder("YYYY-MM-DD")
						.value(date.get())
						.on_change(move |value| date.set(value.to_owned())),
					66,
				)
			}))
			.child(calm::primary_with_reason(
				sketch::SketchPrimary(label).on_press({
					let save = save.clone();
					move || save()
				}),
				reason,
			))
			.on_key(move |key| command_enter(key, &*save));
		if let Some(goal) = row.goal.as_ref().and_then(|goal| goal.id.clone()) {
			let remove = self.clone();
			view = view.child(calm::action("Remove target").on_press(move || {
				remove.submit(
					Command::RemoveTarget(goal.clone()),
					"Removed the target.".into(),
				);
			}));
		}
		view
	}

	fn delete(&self, month: &BudgetMonth, row: &EnvelopeMonth) -> Element {
		let Some(id) = row.envelope.id.clone() else {
			return View();
		};
		let history = remember_keyed(&id, || None::<Result<bool, ()>>);
		let action = self.clone();
		let key = id.clone();
		let entity = month.entity_id.clone();
		let _checked = remember_keyed(&key, move || {
			let mut query = TransactionQuery::new(entity);
			query.envelope_id = Some(id);
			query.limit = 1;
			tasks::spawn(async move {
				let result = action
					.session
					.request(move |client, token| {
						let query = query.clone();
						async move { client.list_transactions(&token, &query).await }
					})
					.await
					.map(|page| !page.items.is_empty())
					.map_err(|_| ());
				history.try_update(|state| *state = Some(result));
			});
			true
		});
		let Some(result) = history.get() else {
			return Text("Checking this category’s history…");
		};
		let Ok(has_history) = result else {
			return Text(
				"Could not check the history. Nothing was deleted. Close this sheet and try again.",
			)
			.role(Role::Alert);
		};
		let confirm = has_history
			|| row.available_minor != 0
			|| row.allocated_minor != 0
			|| row.activity_minor != 0
			|| row.carryover_minor != 0;
		let destination = remember_keyed(&key, || None::<String>);
		let selected = destination.get();
		let action = self.clone();
		let name = row.envelope.name.clone();
		let delete = move || {
			action.submit(
				Command::DeleteCategory(key.clone(), selected.clone()),
				format!("Deleted {name}."),
			);
		};
		if !confirm {
			let key = row.envelope.id.clone();
			let _submit = remember_keyed(&key, move || {
				delete();
				true
			});
			return Text("Deleting the empty category…").role(Role::Status);
		}
		let mut choices = View().class("gap-2")
			.child(Text("This category holds money or has spending history. Choose a category to move it to before deleting it."));
		for other in plan_table::rows(month).filter(|other| other.envelope.id != row.envelope.id) {
			let Some(id) = other.envelope.id.clone() else {
				continue;
			};
			choices = choices.child(
				calm::action(other.envelope.name.clone())
					.aria_pressed(destination.with(|destination| destination.as_ref() == Some(&id)))
					.on_press(move || destination.set(Some(id.clone()))),
			);
		}
		choices.child(calm::primary_with_reason(
			sketch::SketchPrimary("Delete category").on_press(delete),
			destination
				.with(Option::is_none)
				.then(|| "Choose a category to keep the money or history.".into()),
		))
	}
}

/// The moves a group can make: up past the shown group before it and down
/// past the shown group after it, each with every group of the budget,
/// hidden ones included, in the order the move leaves them. The server
/// takes the whole list.
pub(crate) fn group_moves(month: &BudgetMonth, id: &str) -> Vec<(&'static str, Vec<String>)> {
	let ids: Vec<String> = month
		.categories
		.iter()
		.filter_map(|group| group.id.clone())
		.collect();
	// Positions in `month.categories` and in `ids` agree only when every
	// group has an id; a group without one cannot be ordered.
	if ids.len() != month.categories.len() {
		return Vec::new();
	}
	let shown: Vec<usize> = month
		.categories
		.iter()
		.enumerate()
		.filter(|(_, group)| !group.is_hidden)
		.map(|(index, _)| index)
		.collect();
	let Some(at) = shown.iter().position(|&index| ids[index] == id) else {
		return Vec::new();
	};
	let mut moves = Vec::new();
	for (label, other) in [
		(En.plan_group_move_up(), at.checked_sub(1)),
		(
			En.plan_group_move_down(),
			(at + 1 < shown.len()).then_some(at + 1),
		),
	] {
		if let Some(other) = other {
			let mut order = ids.clone();
			let item = order.remove(shown[at]);
			order.insert(shown[other], item);
			moves.push((label, order));
		}
	}
	moves
}

/// Cmd-Enter or Ctrl-Enter anywhere in a sheet's form does what its primary
/// action does.
fn command_enter(key: &KeyPress, save: &dyn Fn()) -> EventOutcome {
	if key.key == "Enter" && (key.meta || key.ctrl) {
		save();
		EventOutcome::Handled
	} else {
		EventOutcome::Unhandled
	}
}

#[cfg(test)]
mod tests {
	use leptoskit_testing::Finder;
	use leptoskit_testing::Queries as _;
	use leptoskit_testing::WidgetTester;

	#[test]
	fn a_new_group_is_named_beside_the_groups_the_budget_has() {
		let envelopes: Vec<serde_json::Value> = ["Rent", "Energy", "Water", "Phone"]
			.iter()
			.enumerate()
			.map(|(index, name)| {
				serde_json::json!({
					"envelope": {"id":name,"entityId":"id","categoryId":"bills","name":name,"sortOrder":index,"isHidden":false,"createdAt":"now","updatedAt":"now"},
					"carryoverMinor":0,"allocatedMinor":10_000,"activityMinor":0,"availableMinor":10_000,"goalUnderfundedMinor":0
				})
			})
			.collect();
		let month: openbudget_api::BudgetMonth = serde_json::from_value(serde_json::json!({
			"entityId": "id", "month": 202612, "currencyCode": "GBP",
			"categories": [
				{"id":"bills","entityId":"id","name":"Bills","sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"},
				{"id":"old","entityId":"id","name":"Old stuff","sortOrder":1,"isHidden":true,"createdAt":"now","updatedAt":"now"},
				{"id":"fun","entityId":"id","name":"Fun","sortOrder":2,"isHidden":false,"createdAt":"now","updatedAt":"now"}
			],
			"summary": {"month":202612,"incomeMinor":0,"uncategorizedMinor":0,"fxDifferenceMinor":0,"allocatedMinor":0,"activityMinor":0,"overspentLastMonthMinor":0,"assignedInFutureMinor":0,"readyToAssignMinor":0,"availableMinor":0},
			"envelopes": envelopes
		}))
		.unwrap();
		let tester = WidgetTester::new(
			move || super::groups_so_far(&month).unwrap(),
			420.0,
			800.0,
		)
		.unwrap();
		// Each visible group with what it holds and what the month assigns;
		// a hidden group stays out.
		tester
			.find(&Finder::label("Bills, Rent, Energy, Water and 1 more, £400.00 assigned"))
			.unwrap();
		tester
			.find(&Finder::label("Fun, No categories yet, £0.00 assigned"))
			.unwrap();
		assert!(tester.query_all_by_text("Old stuff").is_empty());
	}
}
