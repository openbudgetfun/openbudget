//! Transaction selection, details and row actions.

use std::collections::BTreeSet;

use leptoskit::native::EventOutcome;
use leptoskit::native::KeyPress;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_skribble::HighlightKind;
use leptoskit_skribble::WiredHighlight;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::ClearanceStatus;
use openbudget_api::TransactionFlag;
use openbudget_api::TransactionInput;
use openbudget_api::TransactionLineInput;
use openbudget_api::TransactionStatus;
use openbudget_api::TransactionView;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::changes::Change;
use super::changes::Mutation;
use super::entry::amount;
use super::entry::field;
use super::entry::labeled;
use super::table::Ledger;
use super::table::{self};
use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use openbudget_money::Sign;
use crate::components::balances::budget_amount;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::components::tax::coding;
use crate::routes::Accounts;
use crate::services::register;
use crate::services::tasks;
use crate::theme::*;

/// Why a row's actions wait while another change saves.
const WAIT_FOR_CHANGE: &str = "Wait for the current change to finish.";
/// Why a transaction without its original details cannot be deleted.
const UNDO_NEEDS_DETAILS: &str = "The original transaction details are needed to offer Undo.";
/// Why a split transaction's amount and categories cannot be edited.
const SPLIT_FIXED: &str = "The amount and categories stay fixed on a split transaction.";

/// The choice the bulk bar has open for the checked rows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Bulk {
	Flag,
	Delete,
}

#[derive(Clone, Default)]
pub(super) struct Selected {
	checked: BTreeSet<String>,
	anchor: Option<String>,
}

impl Ledger {
	pub(super) fn select(&self, id: &str) {
		let mut route = self.ctx.route.clone();
		route.initial_account_id.clone_from(&self.account.id);
		route.txn = Some(id.to_owned());
		if self.docked {
			self.ctx.navigation.replace(route);
		} else {
			route.sheet = Some("transaction".into());
			if self.ctx.route.sheet.as_deref() == Some("transaction") {
				self.ctx.navigation.replace(route);
			} else {
				self.ctx.navigation.navigate(route);
			}
		}
	}

	fn clear_selection(&self) {
		if self.ctx.route.sheet.is_some() {
			self.ctx.close_sheet();
		} else {
			self.ctx.navigation.replace(Accounts {
				txn: None,
				..self.ctx.route.clone()
			});
		}
	}

	pub(super) fn row_pressed(&self, id: &str) {
		let (extend, toggle, repeated) = click_modifiers();
		if self.wide && (extend || toggle) || !self.wide && self.any_checked() {
			self.check(id, extend);
		} else if self.wide && repeated {
			let row = self
				.rows()
				.iter()
				.find(|row| row.transaction.id.as_deref() == Some(id))
				.cloned();
			if let Some(row) = row {
				self.begin_edit(&row);
			}
		} else {
			self.select(id);
		}
	}

	pub(super) fn is_checked(&self, id: &str) -> bool {
		self.selected.with(|selected| selected.checked.contains(id))
	}

	pub(super) fn any_checked(&self) -> bool {
		self.selected.with(|selected| !selected.checked.is_empty())
	}

	pub(super) fn checked_ids(&self) -> Vec<String> {
		self.selected
			.with(|selected| selected.checked.iter().cloned().collect())
	}

	pub(super) fn replace_checked(&self, ids: impl IntoIterator<Item = String>) {
		let checked = ids.into_iter().collect::<BTreeSet<_>>();
		if !checked.is_empty() {
			self.bulk_focus.request();
		}
		self.selected.set(Selected {
			checked,
			anchor: None,
		});
	}

	pub(super) fn choose_categories(&self) {
		if !self.busy() && self.any_checked() {
			self.ctx.open_sheet(
				self.ctx.route.clone().with_sheet("categorise"),
				self.bulk_focus,
			);
		}
	}

	pub(super) fn check(&self, id: &str, extend: bool) {
		let rows = self.row_ids();
		self.selected.update(|selected| {
			if extend
				&& let Some(anchor) = selected
					.anchor
					.as_ref()
					.and_then(|id| rows.iter().position(|row| row == id))
				&& let Some(index) = rows.iter().position(|row| row == id)
			{
				selected
					.checked
					.extend(rows[anchor.min(index)..=anchor.max(index)].iter().cloned());
			} else {
				if !selected.checked.remove(id) {
					selected.checked.insert(id.to_owned());
				}
				selected.anchor = Some(id.to_owned());
			}
		});
	}

	pub(super) fn bulk_bar(&self) -> Option<Element> {
		let checked = self.selected.with(|selected| selected.checked.clone());
		if checked.is_empty() {
			return None;
		}
		let rows: Vec<_> = self
			.rows()
			.iter()
			.filter(|row| {
				row.transaction
					.id
					.as_ref()
					.is_some_and(|id| checked.contains(id))
			})
			.cloned()
			.collect();
		let tax = if rows.len() != checked.len() || rows.iter().any(|row| row.lines.is_empty()) {
			Text(En.tax_missing_row())
		} else if rows.iter().any(locked) {
			Text(En.tax_reconciled())
		} else if rows.iter().any(|r| r.transfer_peer.is_some()) {
			Text(En.tax_transfer())
		} else {
			self.tax_control(rows.iter().flat_map(|r| r.lines.clone()).collect())
		};
		let clear = self.clone();
		let unclear = self.clone();
		let cleared = rows.clone();
		let flagged = rows.clone();
		let removed = rows.clone();
		let done = self.selected;
		let bulk = self.bulk;
		let assign = self.clone();
		let open = bulk.get();
		let toggle = move |choice: Bulk| {
			move || bulk.update(|open| *open = (*open != Some(choice)).then_some(choice))
		};
		let choices = match open {
			Some(Bulk::Flag) => Some(self.flag_choices(&flagged)),
			Some(Bulk::Delete) => Some(self.delete_choices(&removed)),
			None => None,
		};
		Some(
			View()
				.class(crate::theme::BG_SELECT)
				.child(
					View()
						.test_id("register-bulk")
						.class("flex-row flex-wrap items-center gap-x-4 px-4")
						.child(
							Text(format!("{} selected", checked.len())).class("text-sm font-bold"),
						)
						.child(
							calm::action("Recategorise")
								.unavailable(self.busy().then_some(WAIT_FOR_CHANGE))
								.focus_on(self.bulk_focus)
								.on_press(move || assign.choose_categories()),
						)
						.child(
							calm::action("Clear")
								.class("hidden min-[900px]:flex")
								.unavailable(self.busy().then_some(WAIT_FOR_CHANGE))
								.on_press(move || {
									clear.clear_rows(&cleared, ClearanceStatus::Cleared)
								}),
						)
						.child(
							calm::action("Unclear")
								.class("hidden min-[900px]:flex")
								.unavailable(self.busy().then_some(WAIT_FOR_CHANGE))
								.on_press(move || {
									unclear.clear_rows(&rows, ClearanceStatus::Uncleared)
								}),
						)
						.child(
							calm_forms::disclosure(En.register_flag(), open == Some(Bulk::Flag))
								.unavailable(self.busy().then_some(WAIT_FOR_CHANGE))
								.on_press(toggle(Bulk::Flag)),
						)
						.child(
							calm_forms::disclosure(
								En.register_delete_selected(),
								open == Some(Bulk::Delete),
							)
							.class(crate::theme::TEXT_OVERSPENT_PEN)
							.unavailable(if self.busy() {
								Some(WAIT_FOR_CHANGE)
							} else {
								(!self.writable())
									.then_some("This account's transactions are read-only here.")
							})
							.on_press(toggle(Bulk::Delete)),
						)
						.child(calm::action("Done").on_press(move || {
							bulk.set(None);
							done.set(Selected::default())
						})),
				)
				.children(choices)
				.child(ScrollView().class("max-h-80 w-full px-4").child(tax)),
		)
	}

	/// The flag colours for the checked rows, and clearing their flags.
	fn flag_choices(&self, rows: &[TransactionView]) -> Element {
		let chips = super::view::FLAGS.map(|flag| {
			let ledger = self.clone();
			let rows = rows.to_vec();
			super::view::flag_chip(flag, false)
				.unavailable(self.busy().then_some(WAIT_FOR_CHANGE))
				.on_press(move || ledger.flag(&rows, Some(flag)))
		});
		let ledger = self.clone();
		let rows = rows.to_vec();
		View()
			.role(Role::Group)
			.aria_label(En.register_flag_colour())
			.class("flex-row flex-wrap items-center gap-x-2 gap-y-1.5 px-4 pb-2")
			.children(chips)
			.child(
				calm::action(En.register_clear_flag())
					.unavailable(self.busy().then_some(WAIT_FOR_CHANGE))
					.on_press(move || ledger.flag(&rows, None)),
			)
	}

	/// Asks before deleting the checked rows; reconciled ones stay.
	fn delete_choices(&self, rows: &[TransactionView]) -> Element {
		let deletable: Vec<_> = rows
			.iter()
			.filter(|row| !locked(row) && restore(row).is_some())
			.cloned()
			.collect();
		let kept = rows.len() - deletable.len();
		let ledger = self.clone();
		let keep = self.bulk;
		View()
			.test_id("register-bulk-delete")
			.class("gap-2 px-4 pb-2")
			.child(Text(En.register_delete_confirm(deletable.len() as i64)).class("text-sm"))
			.children((kept > 0).then(|| calm::disabled_reason(En.register_delete_locked())))
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-3")
					.child(
						SketchPrimary(En.register_delete_yes())
							.unavailable(if self.busy() {
								Some(WAIT_FOR_CHANGE)
							} else {
								deletable.is_empty().then_some(En.register_delete_locked())
							})
							.on_press(move || ledger.remove_rows(&deletable)),
					)
					.child(
						calm::action(En.register_delete_keep()).on_press(move || keep.set(None)),
					),
			)
	}

	/// Sets or clears the flag on `rows`; Undo puts each row's own flag back.
	pub(super) fn flag(&self, rows: &[TransactionView], flag: Option<TransactionFlag>) {
		let changes: Vec<_> = rows
			.iter()
			.filter(|row| row.transaction.flag != flag)
			.filter_map(|row| Some((row.transaction.id.clone()?, row.transaction.flag)))
			.collect();
		self.bulk.set(None);
		if changes.is_empty() {
			return;
		}
		let mut before: Vec<(Option<TransactionFlag>, Vec<String>)> = Vec::new();
		for (id, previous) in &changes {
			match before.iter_mut().find(|(flag, _)| flag == previous) {
				Some((_, ids)) => ids.push(id.clone()),
				None => before.push((*previous, vec![id.clone()])),
			}
		}
		let inverse = before
			.into_iter()
			.map(|(flag, ids)| Mutation::Flag { ids, flag })
			.collect::<Vec<_>>();
		let count = changes.len() as i64;
		self.commit(Change {
			message: if flag.is_some() {
				En.register_flagged(count)
			} else {
				En.register_unflagged(count)
			},
			mutation: Mutation::Flag {
				ids: changes.into_iter().map(|(id, _)| id).collect(),
				flag,
			},
			inverse: Some(if inverse.len() == 1 {
				inverse.into_iter().next().expect("one flag")
			} else {
				Mutation::Batch(inverse)
			}),
			preview: None,
			submitted: None,
			cover: None,
		});
	}

	/// Deletes `rows` one after another, the way the earlier app did, with
	/// one Undo that adds them all back.
	pub(super) fn remove_rows(&self, rows: &[TransactionView]) {
		if !self.writable() {
			return;
		}
		let (deletes, restores): (Vec<_>, Vec<_>) = rows
			.iter()
			.filter(|row| !locked(row))
			.filter_map(|row| Some((Mutation::Delete(row.transaction.id.clone()?), restore(row)?)))
			.unzip();
		if deletes.is_empty() {
			return;
		}
		let count = deletes.len() as i64;
		self.bulk.set(None);
		self.selected.set(Selected::default());
		self.commit(Change {
			mutation: Mutation::Batch(deletes),
			inverse: Some(Mutation::Batch(restores)),
			preview: None,
			message: En.register_deleted(count),
			submitted: None,
			cover: None,
		});
	}

	pub(super) fn clear_rows(&self, rows: &[TransactionView], status: ClearanceStatus) {
		let next = status_value(status);
		let changes: Vec<_> = rows
			.iter()
			.filter_map(|row| {
				let previous = row
					.transaction
					.status
					.unwrap_or(TransactionStatus::Uncleared);
				if previous == TransactionStatus::Reconciled || previous == next {
					return None;
				}
				row.transaction.id.clone()
			})
			.collect();
		if changes.is_empty() {
			return;
		}
		let previous = match status {
			ClearanceStatus::Cleared => ClearanceStatus::Uncleared,
			ClearanceStatus::Uncleared => ClearanceStatus::Cleared,
		};
		let verb = if status == ClearanceStatus::Cleared {
			"Cleared"
		} else {
			"Marked uncleared"
		};
		let mut preview = (changes.len() == 1)
			.then(|| {
				rows.iter()
					.find(|row| row.transaction.id.as_ref() == changes.first())
					.cloned()
			})
			.flatten();
		if let Some(row) = &mut preview {
			row.transaction.status = Some(next);
		}
		self.commit(Change {
			message: format!(
				"{verb} {} {}.",
				changes.len(),
				if changes.len() == 1 {
					"transaction"
				} else {
					"transactions"
				}
			),
			mutation: Mutation::Status {
				ids: changes.clone(),
				status,
			},
			inverse: Some(Mutation::Status {
				ids: changes,
				status: previous,
			}),
			preview,
			submitted: None,
			cover: None,
		});
	}

	pub(super) fn toggle_clear(&self, row: &TransactionView) {
		let status = match row.transaction.status {
			Some(TransactionStatus::Reconciled) => return,
			Some(TransactionStatus::Cleared) => ClearanceStatus::Uncleared,
			_ => ClearanceStatus::Cleared,
		};
		self.clear_rows(std::slice::from_ref(row), status);
	}

	pub(super) fn remove(&self, row: &TransactionView) {
		let Some(id) = row.transaction.id.clone() else {
			return;
		};
		if locked(row) || !self.writable() {
			return;
		}
		let Some(inverse) = restore(row) else { return };
		self.commit(Change {
			mutation: Mutation::Delete(id),
			inverse: Some(inverse),
			preview: Some(row.clone()),
			message: {
				let amount = row.transaction.amount_minor;
				let after = self.account.balance_minor.saturating_sub(amount);
				let code = &self.account.currency_code;
				format!(
					"Deleted {} at {}. {} has {}.",
					budget_amount(amount.saturating_abs(), code),
					table::title(row),
					self.account.name,
					budget_amount(after, code)
				)
			},
			submitted: None,
			cover: None,
		});
		self.clear_selection();
	}

	pub(super) fn begin_edit(&self, row: &TransactionView) {
		if locked(row) || !self.writable() {
			return;
		}
		let mut route = self.ctx.route.clone();
		route.txn = row.transaction.id.clone();
		route.initial_account_id.clone_from(&self.account.id);
		route.sheet = Some(
			if row.transfer_peer.is_some() {
				"transfer"
			} else {
				"edit"
			}
			.into(),
		);
		if self.ctx.route.sheet.is_some() {
			self.ctx.navigation.replace(route);
		} else {
			self.ctx.navigation.navigate(route);
		}
	}

	pub(super) fn writable(&self) -> bool {
		register::is_writable(&self.account, &self.ctx.route.entity_id)
	}

	pub(super) fn keyboard(&self, key: &KeyPress) -> EventOutcome {
		if self.ctx.route.sheet.is_some() || key.alt {
			return EventOutcome::Unhandled;
		}
		let modified = key.meta || key.ctrl;
		if (key.key == "/" || modified && key.key.eq_ignore_ascii_case("f")) && !text_focused() {
			focus_search();
			return EventOutcome::Handled;
		}
		if text_focused() {
			return EventOutcome::Unhandled;
		}
		if modified && key.key.eq_ignore_ascii_case("z") && !key.shift {
			self.undo();
			return EventOutcome::Handled;
		}
		if !modified && key.key.eq_ignore_ascii_case("n") && self.writable() {
			self.ctx
				.navigation
				.navigate(self.ctx.route.clone().with_sheet("add"));
			return EventOutcome::Handled;
		}
		let rows = self.rows();
		let focused = focused_transaction();
		let position = focused
			.as_ref()
			.or(self.ctx.route.txn.as_ref())
			.and_then(|id| {
				rows.iter()
					.position(|row| row.transaction.id.as_ref() == Some(id))
			});
		let row = position.and_then(|index| rows.get(index));
		match key.key.as_str() {
			"Escape" if position.is_some() => self.clear_selection(),
			"a" | "A" if modified && self.wide => {
				self.selected
					.update(|selected| selected.checked.extend(self.row_ids()))
			}
			"ArrowUp" | "ArrowDown" | "Home" | "End" if !rows.is_empty() => {
				let index = match key.key.as_str() {
					"Home" => 0,
					"End" => rows.len() - 1,
					"ArrowUp" => position.map_or(0, |index| index.saturating_sub(1)),
					_ => position.map_or(0, |index| (index + 1).min(rows.len() - 1)),
				};
				if let Some(id) = rows[index].transaction.id.as_deref() {
					if key.shift && self.wide {
						self.selected.update(|selected| {
							if selected.anchor.is_none() {
								selected.anchor = row.and_then(|row| row.transaction.id.clone());
							}
						});
						self.check(id, true);
					}
					self.focus.request();
					self.select(id);
				}
			}
			"Enter" if row.is_some() => self.begin_edit(row.expect("selected row")),
			"c" | "C" if row.is_some() && !modified => {
				self.toggle_clear(row.expect("selected row"))
			}
			"r" | "R" if self.any_checked() && !modified => self.choose_categories(),
			"s" | "S" if !modified => {
				if let Some(id) = row
					.filter(|row| row.lines.len() > 1)
					.and_then(|row| row.transaction.id.as_deref())
				{
					self.toggle_split(id);
				}
			}
			"Delete" | "Backspace" if row.is_some() && !modified => {
				self.remove(row.expect("selected row"))
			}
			" " | "x" | "X" if self.wide && !modified => {
				if let Some(id) = row.and_then(|row| row.transaction.id.as_deref()) {
					self.check(id, key.shift);
				}
			}
			_ => return EventOutcome::Unhandled,
		}
		EventOutcome::Handled
	}

	pub(super) fn selected_row(&self) -> Option<TransactionView> {
		let id = self.ctx.route.txn.as_ref()?;
		if let Some(found) = self
			.rows()
			.iter()
			.find(|row| row.transaction.id.as_ref() == Some(id))
			.cloned()
		{
			return Some(found);
		}
		let key = (self.ctx.session.generation(), id);
		let row = remember_keyed(&key, || None::<TransactionView>);
		remember_keyed(&key, || {
			let session = self.ctx.session.clone();
			let id = id.to_owned();
			let account_id = self.account.id.clone();
			tasks::spawn(async move {
				let result = session
					.request(move |client, token| {
						let id = id.clone();
						async move { client.get_transaction(&token, &id).await }
					})
					.await;
				if let Ok(found) = result
					&& Some(&found.transaction.account_id) == account_id.as_ref()
					&& row.try_get_untracked().is_some()
				{
					row.set(Some(found));
				}
			});
			true
		});
		row.get()
	}

	/// A transaction's details: a header naming it, with its close control,
	/// and the body below it.
	fn tax_control(&self, lines: Vec<openbudget_api::TransactionLine>) -> Element {
		if self.busy() {
			return calm::disabled_reason(WAIT_FOR_CHANGE);
		}
		if lines
			.iter()
			.any(|line| line.id.is_none() || line.amount_minor.is_none())
		{
			return Text(En.tax_missing_row());
		}
		let ledger = self.clone();
		coding::control(
			&self.ctx.session,
			&self.ctx.navigation,
			&self.ctx.route.entity_id,
			coding::Target::Lines(lines, self.account.currency_code.clone()),
			move |_| {
				ledger
					.ctx
					.memory
					.update(|state| state.announce(En.tax_category_sheet_saved().into()));
				ledger.selected.try_set(Selected::default());
				ledger.load(false);
			},
		)
	}

	pub(super) fn details(&self, row: &TransactionView) -> (Element, Element) {
		let name = table::title(row);
		let transaction = &row.transaction;
		let status = transaction.status.unwrap_or(TransactionStatus::Uncleared);
		let category = self.category_label(row);
		let date = calm_forms::display_date(&transaction.date);
		// The direction is said in words and colour, not a minus sign.
		let amount = budget_amount(
			transaction.amount_minor.saturating_abs(),
			&row.account_currency_code,
		);
		let direction = match transaction.amount_minor.signum() {
			-1 => "Spent",
			1 => "Received",
			_ => "Nothing moved",
		};
		// Red is kept for money that is overspent or owed: an ordinary
		// payment wears the quiet marker, money in the green one.
		let on_amount = if transaction.amount_minor > 0 {
			FUNDED_MARKER
		} else {
			NOTHING_LEFT_MARKER
		};
		let state = match status {
			TransactionStatus::Uncleared => "Uncleared",
			TransactionStatus::Cleared => "Cleared",
			TransactionStatus::Reconciled => "Reconciled",
		};
		let close = self.clone();
		let edit = self.clone();
		let edit_row = row.clone();
		let clear = self.clone();
		let clear_row = row.clone();
		let delete = self.clone();
		let delete_row = row.clone();
		let deleting_available = restore(row).is_some();
		let header = View()
			.class("flex-row items-center justify-between gap-2")
			.child(
				Heading(2, name)
					.class(DISPLAY)
					.class("min-w-0 flex-1").class(crate::theme::SHEET_TITLE),
			)
			.child(
				ledger_layout::icon_button("Close transaction", Icon::Close)
					.on_press(move || close.clear_selection()),
			);
		let mut detail = View()
			.class("gap-3")
			.child(
				Text(direction)
					.class("text-sm font-semibold")
					.class(crate::theme::TEXT_INK_2),
			)
			.child(detail_marker(
				Text(amount).class(FIGURES).class("text-4xl"),
				on_amount,
				65,
			))
			.child(calm::rule(calm::Rule::Strong))
			.child(detail_field("Date", Text(date).class("text-sm")))
			.child(detail_field(
				"Account",
				Text(format!(
					"{} · {}",
					row.account_name, row.account_currency_code
				))
				.class("text-sm"),
			))
			.children((!category.is_empty()).then(|| {
				detail_field(
					"Category",
					detail_marker(
						Text(category.clone()).class("text-sm font-semibold"),
						BALLPOINT_MIST,
						31,
					),
				)
			}))
			.children(self.category_month(row))
			.children(
				(category.is_empty() && row.transfer_peer.is_none() && transaction.amount_minor > 0)
					.then(|| {
						detail_field(
							"Category",
							detail_marker(
								Text("Ready to assign").class("text-sm font-semibold"),
								FUNDED_MARKER,
								31,
							),
						)
					}),
			)
			.child(detail_field(
				"Memo",
				match transaction
					.memo
					.as_deref()
					.filter(|memo| !memo.trim().is_empty())
				{
					Some(memo) => Text(memo.to_owned()).class("text-sm"),
					None => Text("No memo")
						.class("text-sm italic")
						.class(crate::theme::TEXT_INK_3),
				},
			))
			.child(detail_field(
				"Status",
				View()
					.class("flex-row items-center gap-2")
					.child(table::clearance_mark(status))
					.child(Text(state).class("text-sm")),
			))
			.child(self.flag_field(row));
		if let Some(payee) = row
			.payee_name
			.as_ref()
			.filter(|payee| **payee != table::title(row))
		{
			detail = detail.child(detail_field("Payee", Text(payee.clone()).class("text-sm")));
		}
		if let Some(peer) = &row.transfer_peer {
			let target = Accounts {
				txn: peer.transaction_id.clone(),
				..Accounts::for_account(
					peer.entity_id
						.as_deref()
						.unwrap_or(&self.ctx.route.entity_id),
					peer.account_id.clone(),
				)
			};
			let label = format!("Open transfer in {}", peer.account_name);
			detail = detail.child(
				View()
					.class("gap-1")
					.child(calm::rule(calm::Rule::Light))
					.children(peer.amount_minor.zip(peer.currency_code.as_deref()).map(
						|(minor, code)| {
							detail_field(
								"Other side",
								Text(budget_amount(minor, code)).class(FIGURES),
							)
						},
					))
					.child(
						self.ctx
							.navigation
							.link(target, &label)
							.role(Role::Link)
							.class("min-h-11 flex-row items-center gap-1 rounded-lg px-1")
							.class(crate::theme::HOVER_BG_MIST)
							.child(Icon::Transfer.draw("size-4 shrink-0", BALLPOINT))
							.child(Text(label).class(BODY).class("text-base")),
					),
			);
		}
		if let Some(id) = &transaction.id {
			detail = detail.children(crate::components::linked_documents::section(
				&self.ctx.session,
				&self.ctx.route.entity_id,
				crate::components::linked_documents::Owner::Transaction(id.clone()),
			));
		}
		if locked(row) {
			return (
				header,
				detail
					.child(Text("This is reconciled and locked.").class("text-sm"))
					.child(
						Text("Record an adjustment if the statement balance needs correcting.")
							.class("text-sm"),
					),
			);
		}
		if !self.writable() {
			return (header, detail);
		}
		if row.transfer_peer.is_none() {
			for (index, line) in row.lines.iter().enumerate() {
				let amount = line
					.amount_minor
					.map(|n| budget_amount(n, &row.account_currency_code))
					.unwrap_or_default();
				let code = line.tax_category_code.as_deref();
				// One line reads as the transaction's own tax field; a split
				// names each line with its amount.
				let label = if row.lines.len() == 1 {
					"Tax".to_owned()
				} else {
					format!("{} · {amount}", En.tax_line(&(index + 1).to_string()))
				};
				detail = detail.child(tax_field(
					&label,
					code,
					self.tax_control(vec![line.clone()]),
				));
			}
		}
		let body = detail
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-3")
					.child(
						// Editing is the panel's own main step.
						crate::components::sketch::SketchPrimary("Edit")
							.class("w-24!")
							.unavailable(self.busy().then_some(WAIT_FOR_CHANGE))
							.on_press(move || edit.begin_edit(&edit_row)),
					)
					.child(
						ledger_layout::quiet_action(
							if status == TransactionStatus::Cleared {
								"Mark uncleared"
							} else {
								"Mark cleared"
							},
							if status == TransactionStatus::Cleared {
								Icon::Circle
							} else {
								Icon::Check
							},
						)
						.unavailable(self.busy().then_some(WAIT_FOR_CHANGE))
						.on_press(move || clear.toggle_clear(&clear_row)),
					),
			)
			.child(
				ledger_layout::quiet_action("Select transaction", Icon::Check)
					.class("min-[900px]:hidden")
					.on_press({
						let select = self.clone();
						let id = transaction.id.clone().unwrap_or_default();
						move || {
							if !id.is_empty() {
								select.check(&id, false);
								select.clear_selection();
							}
						}
					}),
			)
			.child(
				View()
					.class("mt-3")
					.child(calm::rule(calm::Rule::Light))
					.child(
						calm::danger_action("Delete")
							.unavailable(if self.busy() {
								Some(WAIT_FOR_CHANGE)
							} else {
								(!deleting_available).then_some(UNDO_NEEDS_DETAILS)
							})
							.on_press(move || delete.remove(&delete_row)),
					)
					.children(if self.busy() {
						Some(calm::disabled_reason(WAIT_FOR_CHANGE))
					} else if !deleting_available {
						Some(calm::disabled_reason(UNDO_NEEDS_DETAILS))
					} else {
						None
					}),
			);
		(header, body)
	}
}

impl Ledger {
	/// A row's flag: its colour in words, and chips to change it where the
	/// account can be written to.
	fn flag_field(&self, row: &TransactionView) -> Element {
		let current = row.transaction.flag;
		if !self.writable() || row.transaction.id.is_none() {
			return detail_field(
				En.register_flag(),
				Text(current.map_or("—", super::view::flag_label)).class("text-sm"),
			);
		}
		let chips = super::view::FLAGS.map(|flag| {
			let ledger = self.clone();
			let row = row.clone();
			let next = (current != Some(flag)).then_some(flag);
			super::view::flag_dot(flag, current == Some(flag))
				.unavailable(self.busy().then_some(WAIT_FOR_CHANGE))
				.on_press(move || ledger.flag(std::slice::from_ref(&row), next))
		});
		detail_field(
			En.register_flag(),
			View()
				.role(Role::Group)
				.aria_label(En.register_flag_colour())
				.class("flex-row flex-wrap items-center gap-x-0.5")
				.children(chips)
				.children(current.map(|flag| {
					Text(super::view::flag_label(flag))
						.class("pl-1 text-sm font-semibold")
						.class(crate::theme::TEXT_INK_2)
				})),
		)
	}

	/// How the spending's category stands in the transaction's month, on a
	/// wide window where the pane has room: what was spent of what it had
	/// and what is left, so a purchase is read against its plan. Read once
	/// per category month; nothing shows until it arrives.
	fn category_month(&self, row: &TransactionView) -> Option<Element> {
		use chrono::Datelike;
		if !crate::navigation::table_width()
			|| row.transfer_peer.is_some()
			|| row.transaction.amount_minor >= 0
			|| row.lines.len() > 1
		{
			return None;
		}
		let envelope_id = row.lines.first()?.envelope_id.clone()?;
		let day = table::date(&row.transaction.date)?;
		let key = day.year() * 100 + day.month() as i32;
		let entity = self.ctx.route.entity_id.clone();
		let session = self.ctx.session.clone();
		let month = remember_keyed(
			&("category-month", session.generation(), &entity, key),
			|| None::<openbudget_api::BudgetMonth>,
		);
		let read_key = ("category-month-read", session.generation(), entity.clone(), key);
		remember_keyed(
			&read_key,
			move || {
				tasks::spawn(async move {
					let read = session
						.request(move |client, token| {
							let entity = entity.clone();
							async move { client.budget_month(&token, &entity, key).await }
						})
						.await;
					if let Ok(read) = read {
						let _ = month.try_set(Some(read));
					}
				});
				true
			},
		);
		let snapshot = month.get()?;
		if snapshot.currency_code != row.account_currency_code {
			return None;
		}
		let envelope = snapshot
			.envelopes
			.iter()
			.find(|item| item.envelope.id.as_deref() == Some(envelope_id.as_str()))?;
		let had = envelope.carryover_minor.saturating_add(envelope.allocated_minor);
		let spent = envelope.activity_minor.saturating_neg().max(0);
		let left = envelope.available_minor;
		let currency = snapshot.currency_code.as_str();
		let name = envelope.envelope.name.clone();
		let hue = crate::theme::hue_for(&name);
		let month_name = day.format("%B").to_string();
		let words = if left < 0 {
			format!(
				"{} over in {month_name}, after {} spent of {}",
				budget_amount(-left, currency),
				budget_amount(spent, currency),
				budget_amount(had.max(0), currency)
			)
		} else {
			format!(
				"{} left in {month_name}, after {} spent of {}",
				budget_amount(left, currency),
				budget_amount(spent, currency),
				budget_amount(had.max(0), currency)
			)
		};
		let mut shares = vec![crate::components::charts::Share::new(
			"Spent",
			spent,
			hue,
		)];
		if left > 0 {
			shares.push(crate::components::charts::Share::new(
				"Left",
				left,
				crate::theme::MINT,
			));
		}
		Some(
			View()
				.test_id("transaction-category-month")
				.class("gap-2 pt-1")
				.child(calm::rule(calm::Rule::Light))
				.child(
					Text(format!("{name} in {month_name}"))
						.class("text-sm font-semibold")
						.class(crate::theme::TEXT_INK_2),
				)
				.child(
					Text(words)
						.class("text-sm")
						.class(tone_class("text", if left < 0 { OVERSPENT_PEN } else { INK })),
				)
				.children((spent > 0 || left > 0).then(|| {
					crate::components::charts::ShareBar::new(
						"transaction-category-bar",
						&format!("{name} in {month_name}"),
						currency.to_owned(),
						shares,
					)
					.render()
				})),
		)
	}
}

fn detail_field(label: &str, value: Element) -> Element {
	View()
		.class("flex-row flex-wrap items-center gap-x-3 gap-y-1")
		.child(
			Text(label.to_owned())
				.class("w-16 text-[0.8125rem]")
				.class(crate::theme::TEXT_INK_3),
		)
		.child(View().class("min-w-0 flex-1").child(value))
}

/// A line's tax category, and the control that changes it. A browser sizes
/// each by its longest line before wrapping it, so both are held to the row's
/// width, and a category's code may break after its dots.
pub(super) fn tax_field(label: &str, code: Option<&str>, control: Element) -> Element {
	let value = match code {
		Some(code) => Text(code.replace('.', ".\u{200b}")),
		None => Text(En.tax_category_not_set()).class(crate::theme::TEXT_INK_3),
	};
	let held = || View().class("min-w-0 max-w-full");
	detail_field(
		label,
		View()
			.class("w-full flex-row flex-wrap items-center gap-x-2")
			.child(held().child(value.class("text-sm")))
			.child(held().child(control)),
	)
}

fn detail_marker(value: Element, marker: leptoskit_skribble::Tone, seed: i64) -> Element {
	WiredHighlight::builder()
		.theme(OPENBUDGET)
		.kind(HighlightKind::Marker)
		.color(marker)
		.seed(seed)
		.class("self-start")
		.children(
			Fragment::new().with(
				value
					.class("px-1")
					.class(tone_class("text", OPENBUDGET.on(marker))),
			),
		)
		.build()
}

fn restore(row: &TransactionView) -> Option<Mutation> {
	if row.transfer_peer.is_some() {
		return super::transfer::original(row).map(|input| Mutation::Transfer { id: None, input });
	}
	Some(Mutation::Create(original_input(row)))
}

pub(super) fn status_value(status: ClearanceStatus) -> TransactionStatus {
	match status {
		ClearanceStatus::Cleared => TransactionStatus::Cleared,
		ClearanceStatus::Uncleared => TransactionStatus::Uncleared,
	}
}

pub(super) fn locked(row: &TransactionView) -> bool {
	row.transaction.status == Some(TransactionStatus::Reconciled)
}

pub(super) fn original_input(row: &TransactionView) -> TransactionInput {
	let txn = &row.transaction;
	let lines = row
		.lines
		.iter()
		.filter_map(|line| {
			let mut input = TransactionLineInput::new(line.amount_minor?, line.envelope_id.clone());
			input.memo.clone_from(&line.memo);
			input.ledger_account_id.clone_from(&line.ledger_account_id);
			input.tax_category_code.clone_from(&line.tax_category_code);
			input.business_use_percent = line.business_use_percent;
			input.sales_tax_minor = line.sales_tax_minor;
			Some(input)
		})
		.collect();
	let mut input = TransactionInput::new(
		txn.account_id.clone(),
		txn.date.clone(),
		txn.amount_minor,
		txn.description.clone().unwrap_or_default(),
		lines,
	)
	.with_status(txn.status.unwrap_or(TransactionStatus::Uncleared));
	input.payee_id.clone_from(&txn.payee_id);
	input.memo.clone_from(&txn.memo);
	input.fx_rate.clone_from(&txn.fx_rate);
	input.flag = txn.flag;
	input
}

#[derive(Clone)]
struct Edit {
	payee: String,
	memo: String,
	outflow: String,
	inflow: String,
	category: Option<String>,
}

pub(super) fn editor(ledger: &Ledger, row: &TransactionView, inline: bool) -> Element {
	let row = row.clone();
	let txn = &row.transaction;
	let currency = &row.account_currency_code;
	let decimals = openbudget_money::currency_decimals_for_code(currency);
	let key = (ledger.ctx.session.generation(), txn.id.as_deref());
	let draft = remember_keyed(&key, || {
		Edit {
			payee: row
				.payee_name
				.clone()
				.or_else(|| txn.description.clone())
				.unwrap_or_default(),
			memo: txn.memo.clone().unwrap_or_default(),
			outflow: if txn.amount_minor < 0 {
				openbudget_money::format_minor_units(txn.amount_minor.saturating_abs(), decimals)
			} else {
				String::new()
			},
			inflow: if txn.amount_minor >= 0 {
				openbudget_money::format_minor_units(txn.amount_minor, decimals)
			} else {
				String::new()
			},
			category: row.lines.first().and_then(|line| line.envelope_id.clone()),
		}
	});
	let choosing = remember_keyed(&key, || false);
	let to_payee = FocusRequest::new();
	let to_category = FocusRequest::new();
	remember_keyed(&key, || {
		if inline {
			to_payee.request();
		}
		true
	});
	let current = draft.get();
	let minor = if current.inflow.is_empty() {
		amount(&current.outflow, currency).and_then(i64::checked_neg)
	} else {
		amount(&current.inflow, currency)
	};
	let valid = minor.is_some_and(|minor| minor != 0)
		&& !current.payee.trim().is_empty()
		&& (row.lines.len() <= 1 || minor == Some(txn.amount_minor));
	let edit = ledger.clone();
	let edited = row.clone();
	let save = std::sync::Arc::new(move || {
		let (Some(id), Some(minor)) = (edited.transaction.id.clone(), minor.filter(|_| valid))
		else {
			return;
		};
		if edit.busy() {
			return;
		}
		let current = draft.get_untracked();
		let original = original_input(&edited);
		let mut input = original.clone();
		input.amount_minor = minor;
		input.description = current.payee.trim().to_owned();
		input.memo = Some(current.memo.trim().to_owned());
		if Some(&current.payee) != edited.payee_name.as_ref() {
			input.payee_id = None;
			input.payee_name = Some(current.payee.clone());
		}
		if edited.lines.len() <= 1 {
			if let Some(line) = input.lines.first_mut() {
				line.amount_minor = minor;
				line.envelope_id.clone_from(&current.category);
			} else if minor < 0 {
				input
					.lines
					.push(TransactionLineInput::new(minor, current.category.clone()));
			}
			if minor > 0
				&& input
					.lines
					.iter()
					.all(|line| line.ledger_account_id.is_none())
			{
				input.lines.clear();
			}
		}
		let mut preview = edited.clone();
		preview.transaction.amount_minor = minor;
		preview.transaction.description = Some(input.description.clone());
		preview.transaction.memo.clone_from(&input.memo);
		if let Some(line) = preview.lines.first_mut()
			&& edited.lines.len() == 1
		{
			line.amount_minor = Some(minor);
			line.envelope_id.clone_from(&current.category);
		}
		edit.commit(Change {
			mutation: Mutation::Update {
				id: id.clone(),
				input,
			},
			inverse: Some(Mutation::Update {
				id,
				input: original,
			}),
			message: format!(
				"Saved {} at {}.",
				budget_amount(minor.saturating_abs(), &edited.account_currency_code),
				current.payee
			),
			preview: Some(preview),
			submitted: None,
			cover: None,
		});
		edit.ctx.close_sheet();
	});
	let name = current
		.category
		.as_deref()
		.and_then(|id| ledger.category(id))
		.unwrap_or_else(|| "Uncategorised".into());
	let payee = field("Payee", &current.payee)
		.focus_on(to_payee)
		.on_change(move |text| draft.update(|draft| draft.payee = text.to_owned()));
	let category = calm::action(if row.lines.len() > 1 {
		ledger.category_label(&row)
	} else {
		name
	})
	.focus_on(to_category)
	.unavailable((row.lines.len() > 1).then_some(SPLIT_FIXED))
	.on_press(move || choosing.set(!choosing.get()));
	let memo = field("Memo", &current.memo)
		.on_change(move |text| draft.update(|draft| draft.memo = text.to_owned()));
	let fixed = (row.lines.len() > 1).then_some(SPLIT_FIXED);
	let spent = NumberField::of(
		&(&key, "outflow"),
		Kind::money(currency, Sign::Unsigned),
		&current.outflow,
		move |text| {
			draft.update(|draft| {
				draft.outflow = text;
				draft.inflow.clear();
			})
		},
	);
	let received = NumberField::of(
		&(&key, "inflow"),
		Kind::money(currency, Sign::Unsigned),
		&current.inflow,
		move |text| {
			draft.update(|draft| {
				draft.inflow = text;
				draft.outflow.clear();
			})
		},
	);
	let outflow = spent.cell("Spent", &current.outflow, "Spent", fixed, |input| input);
	let inflow = received.cell("Received", &current.inflow, "Received", fixed, |input| input);
	let close = ledger.ctx.clone();
	let escape = close.clone();
	let reason = if ledger.busy() {
		Some("Wait for the current change to finish.".to_owned())
	} else if !valid {
		Some("Enter an amount and a payee.".to_owned())
	} else {
		None
	};
	let buttons = View()
		.class("flex-row flex-wrap items-center gap-x-3")
		.child(calm::primary_with_reason(
			SketchPrimary("Save changes").on_press({
				let save = save.clone();
				move || save()
			}),
			reason,
		))
		.child(calm::action("Cancel").on_press(move || close.close_sheet()))
		.children((row.lines.len() > 1).then(|| calm::disabled_reason(SPLIT_FIXED)));
	let content = if inline {
		View()
			.test_id("register-edit-row")
			.class(crate::theme::BG_SELECT)
			.child(
				View()
					.role(Role::Row)
					.test_id("register-edit-cells")
					.class(table::ROW)
					.class("min-h-11")
					.child(View().class(table::CHECK))
					.child(
						Text(calm_forms::display_date(&txn.date))
							.class(table::DATE)
							.class("text-[0.8125rem]"),
					)
					.child(payee.class(table::PAYEE))
					.child(category.class(table::CATEGORY))
					.child(outflow.class(table::MONEY))
					.child(inflow.class(table::MONEY))
					.child(memo.class("min-w-0 flex-[2]"))
					.child(View().class(table::CLEARED)),
			)
			.child(buttons.class("px-4"))
	} else {
		View()
			.class("gap-2")
			.child(calm::sheet_title("Edit transaction"))
			.children(
				crate::services::live::observe(
					&ledger.ctx.route.entity_id,
					&key,
					crate::services::live::Area::Register,
					true,
				)
				.notice(),
			)
			.child(labeled("Payee", payee))
			.child(category)
			.child(labeled("Memo", memo))
			.child(labeled("Spent", outflow))
			.children(spent.open_pad("Spent", &current.outflow, None))
			.child(labeled("Received", inflow))
			.children(received.open_pad("Received", &current.inflow, None))
			.child(buttons)
	};
	let content = content.children(choosing.get().then(|| {
		View().class("h-48 shrink-0").child(
			ScrollView()
				.class("min-h-0 flex-1")
				.child(
					View()
						.class("gap-1 px-4")
						.children(ledger.categories.with(|rows| {
							rows.iter()
								.map(|category| {
									let id = category.id.clone();
									calm::action(category.name.clone()).on_press(move || {
										draft.update(|draft| draft.category.clone_from(&id));
										choosing.set(false);
										to_category.request();
									})
								})
								.collect::<Vec<_>>()
						})),
				),
		)
	}));
	let content = content.on_key(move |key| {
		if key.key == "Escape" && inline {
			escape.close_sheet();
			EventOutcome::Handled
		} else if key.key == "Enter" && (inline && text_focused() || key.ctrl || key.meta) {
			save();
			EventOutcome::Handled
		} else {
			EventOutcome::Unhandled
		}
	});
	if inline {
		content
	} else {
		let close = ledger.ctx.clone();
		ledger_layout::sheet(
			"Edit transaction",
			"register-edit-sheet",
			ledger_layout::Form::Full,
			ledger_layout::pane(content),
			move || close.close_sheet(),
		)
	}
}

pub(super) fn click_modifiers() -> (bool, bool, bool) {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	if let Some(event) =
		web_sys::window().and_then(|window| js_sys::Reflect::get(&window, &"event".into()).ok())
	{
		let get = |name: &str| js_sys::Reflect::get(&event, &name.into()).ok();
		let flag = |name: &str| {
			get(name)
				.and_then(|value| value.as_bool())
				.unwrap_or_default()
		};
		return (
			flag("shiftKey"),
			flag("metaKey") || flag("ctrlKey"),
			get("detail")
				.and_then(|value| value.as_f64())
				.is_some_and(|count| count >= 2.0),
		);
	}
	(false, false, false)
}

pub(super) fn text_focused() -> bool {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	if let Some(field) = web_sys::window()
		.and_then(|window| window.document())
		.and_then(|doc| doc.active_element())
	{
		return matches!(field.tag_name().as_str(), "INPUT" | "TEXTAREA");
	}
	false
}

pub(super) fn focused_transaction() -> Option<String> {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	{
		return web_sys::window()?
			.document()?
			.active_element()?
			.id()
			.strip_prefix("register-row-")
			.map(str::to_owned);
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	None
}

fn focus_search() {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	{
		use wasm_bindgen::JsCast;
		if let Some(field) = web_sys::window()
			.and_then(|window| window.document())
			.and_then(|doc| {
				doc.query_selector("#register-search input, input#register-search")
					.ok()
					.flatten()
			})
			.and_then(|field| field.dyn_into::<web_sys::HtmlElement>().ok())
		{
			let _ = field.focus();
		}
	}
}
