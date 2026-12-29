//! Relative Plan writes, optimistic figures and session-only undo.

use chrono::Datelike;
use chrono::NaiveDate;
use leptoskit::native::EventOutcome;
use leptoskit::native::KeyPress;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::format_minor_units;
use openbudget_money::Sign;
use openbudget_money::evaluate_input;
use openbudget_api::BudgetMonth;
use openbudget_api::EnvelopeGoalKind;
use openbudget_api::EnvelopeMonth;
use openbudget_api::Error;
use leptoskit::reactive::ArcRwSignal;

use crate::components::balances::budget_amount;
use crate::components::calm;
use crate::components::ledger_layout;
use crate::components::nest::Reaction;
use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use crate::components::number_field::Pad;
use crate::components::plan_inspector;
use crate::components::plan_table;
use crate::components::plan_table::Selection;
use crate::components::sketch;
use crate::navigation;
use crate::routes::budgets::entity_id::plan::month_date;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::theme::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Transfer {
	pub(crate) from: Option<String>,
	pub(crate) to: Option<String>,
	pub(crate) minor: i64,
}

impl Transfer {
	pub(crate) fn for_assignment(id: &str, before: i64, after: i64) -> Option<Self> {
		let delta = after.checked_sub(before)?;
		match delta.cmp(&0) {
			std::cmp::Ordering::Equal => None,
			std::cmp::Ordering::Greater => {
				Some(Self {
					from: None,
					to: Some(id.to_owned()),
					minor: delta,
				})
			}
			std::cmp::Ordering::Less => {
				Some(Self {
					from: Some(id.to_owned()),
					to: None,
					minor: delta.checked_neg()?,
				})
			}
		}
	}

	fn reverse(&self) -> Self {
		Self {
			from: self.to.clone(),
			to: self.from.clone(),
			minor: self.minor,
		}
	}

	fn delta(&self, id: &str) -> i64 {
		if self.to.as_deref() == Some(id) {
			self.minor
		} else if self.from.as_deref() == Some(id) {
			-self.minor
		} else {
			0
		}
	}
}

#[derive(Clone)]
pub(crate) struct Change {
	pub(crate) label: String,
	pub(crate) moves: Vec<Transfer>,
}

impl Change {
	fn reverse(&self) -> Self {
		Self {
			label: self.label.clone(),
			moves: self.moves.iter().rev().map(Transfer::reverse).collect(),
		}
	}

	fn touches(&self, id: &str) -> bool {
		self.moves.iter().any(|entry| entry.delta(id) != 0)
	}
}

#[derive(Clone, Copy)]
enum Write {
	Apply,
	Undo,
	Redo,
}

#[derive(Clone)]
struct Failed {
	change: Change,
	mode: Write,
	retryable: bool,
}

#[derive(Clone)]
struct Draft {
	id: String,
	before: i64,
	text: String,
	/// Whether `text` is a whole figure put there for the person, the
	/// current amount or a shortcut's, which the first key on the keypad
	/// replaces rather than extends.
	whole: bool,
	error: Option<String>,
}

#[derive(Clone, Default)]
struct History {
	undo: Vec<Change>,
	redo: Vec<Change>,
}

impl History {
	fn record(&mut self, mode: Write, mut change: Change, applied: usize) {
		if applied == 0 {
			return;
		}
		change.moves.truncate(applied);
		match mode {
			Write::Apply => {
				self.redo.clear();
				self.undo.push(change);
				if self.undo.len() > 50 {
					self.undo.remove(0);
				}
			}
			Write::Undo => {
				consume(&mut self.undo, applied, true);
				self.redo.push(change.reverse());
			}
			Write::Redo => {
				consume(&mut self.redo, applied, false);
				self.undo.push(change);
			}
		}
	}
}

#[derive(Clone, Default)]
pub(crate) struct SessionHistory(std::sync::Arc<std::sync::Mutex<HistoryByMonth>>);

type HistoryByMonth = std::collections::BTreeMap<(String, i32), ArcRwSignal<History>>;

impl SessionHistory {
	fn for_month(&self, entity: &str, month: i32) -> ArcRwSignal<History> {
		self.0
			.lock()
			.expect("Plan history lock poisoned")
			.entry((entity.to_owned(), month))
			.or_insert_with(|| ArcRwSignal::new(History::default()))
			.clone()
	}

	pub(crate) fn clear(&self) {
		self.0.lock().expect("Plan history lock poisoned").clear();
	}
}

impl crate::services::session::SessionSlot for SessionHistory {
	fn on_sign_out(&self) {
		self.clear();
	}

	fn on_accept(&self, _switched: bool, _reauthenticated: bool) {
		self.clear();
	}
}

impl Session {
	pub(crate) fn plan_history(&self) -> SessionHistory {
		self.slot()
	}
}

fn consume(stack: &mut Vec<Change>, count: usize, from_end: bool) {
	if let Some(last) = stack.last_mut() {
		if from_end {
			last.moves.truncate(last.moves.len().saturating_sub(count));
		} else {
			last.moves.drain(..count.min(last.moves.len()));
		}
		if last.moves.is_empty() {
			stack.pop();
		}
	}
}

#[derive(Clone)]
pub(crate) struct Money {
	session: Session,
	entity: String,
	month: i32,
	pub(crate) currency: String,
	confirmed: RwSignal<Option<BudgetMonth>>,
	pending: RwSignal<Option<Change>>,
	failed: RwSignal<Option<Failed>>,
	history: ArcRwSignal<History>,
	notice: RwSignal<(String, Option<Reaction>)>,
	progress: RwSignal<Option<(usize, usize)>>,
	draft: RwSignal<Option<Draft>>,
	pub(crate) read_only: bool,
	edit_focus: FocusRequest,
}

impl Money {
	pub(crate) fn for_month(
		month: &BudgetMonth,
		session: &Session,
		confirmed: RwSignal<Option<BudgetMonth>>,
		read_only: bool,
	) -> Self {
		let key = (session.generation(), &month.entity_id, month.month);
		Self {
			session: session.clone(),
			entity: month.entity_id.clone(),
			month: month.month,
			currency: month.currency_code.clone(),
			confirmed,
			pending: remember_keyed(&key, || None::<Change>),
			failed: remember_keyed(&key, || None::<Failed>),
			history: session
				.plan_history()
				.for_month(&month.entity_id, month.month),
			notice: remember_keyed(&key, Default::default),
			progress: remember_keyed(&key, || None::<(usize, usize)>),
			draft: remember_keyed(&key, || None::<Draft>),
			read_only,
			edit_focus: FocusRequest::new(),
		}
	}

	pub(crate) fn display(&self, mut month: BudgetMonth) -> BudgetMonth {
		let overlay = self
			.pending
			.get()
			.or_else(|| self.failed.get().map(|failure| failure.change));
		if let Some(change) = overlay {
			for transfer in &change.moves {
				preview(&mut month, transfer);
			}
		}
		month
	}

	pub(crate) fn session(&self) -> &Session {
		&self.session
	}

	pub(crate) fn blocked(&self) -> bool {
		self.read_only || self.pending.with(Option::is_some) || self.failed.with(Option::is_some)
	}

	pub(crate) fn apply(&self, change: Change) {
		if !self.blocked() && !change.moves.is_empty() {
			self.run(change, Write::Apply);
		}
	}

	fn run(&self, change: Change, mode: Write) {
		let money = self.clone();
		let Some(initial) = self
			.confirmed
			.get_untracked()
			.filter(|month| month.month == self.month && month.entity_id == self.entity)
		else {
			return;
		};
		let count = change.moves.len();
		self.failed.set(None);
		self.pending.set(Some(change.clone()));
		if count > 1 {
			self.progress.set(Some((0, count)));
		}
		let action = match mode {
			Write::Apply => change.label.clone(),
			Write::Undo => format!("Undone: {}", change.label),
			Write::Redo => format!("Redone: {}", change.label),
		};

		let mut optimistic = initial.clone();
		for transfer in &change.moves {
			preview(&mut optimistic, transfer);
		}
		self.notice.set((format!(
			"{action}. {} ready to assign.",
			budget_amount(optimistic.summary.ready_to_assign_minor, &self.currency)
		), None));
		tasks::spawn(async move {
			let mut latest = initial.clone();
			let mut applied = 0;
			let mut failure = None;
			for transfer in &change.moves {
				let request = transfer.clone();
				let entity = money.entity.clone();
				let month = money.month;
				let result = money
					.session
					.request(move |client, token| {
						let (entity, request) = (entity.clone(), request.clone());
						async move {
							client
								.move_money(
									&token,
									&entity,
									month,
									request.from.as_deref(),
									request.to.as_deref(),
									request.minor,
								)
								.await
						}
					})
					.await;
				match result {
					Ok(snapshot)
						if snapshot.entity_id == money.entity && snapshot.month == money.month =>
					{
						latest = snapshot;
						applied += 1;
						if count > 1 {
							money
								.progress
								.try_update(|status| *status = Some((applied, count)));
						}
					}
					other => {
						let rejected = matches!(
							other,
							Err(SessionError::Request(Error::Server {
								status: 400..=499,
								..
							}))
						);
						failure = Some(rejected);
						break;
					}
				}
			}
			if money.pending.try_get_untracked().is_none() {
				return;
			}
			let remaining = budget_amount(latest.summary.ready_to_assign_minor, &money.currency);
			let message = match failure {
				None => format!("{action}. {remaining} ready to assign."),
				Some(true) if count == 1 => {
					money.failed.set(Some(Failed {
						change: change.clone(),
						mode,
						retryable: true,
					}));
					format!("{action} was not saved. Try again, or undo it.")
				}
				Some(false) if count == 1 => {
					money.failed.set(Some(Failed {
						change: change.clone(),
						mode,
						retryable: false,
					}));
					"Could not confirm this change. Your entry is kept. Reload the month before trying again.".into()
				}
				Some(rejected) => {
					let done = describe_moves(&initial, &change.moves[..applied]);
					let not_sent_at = if rejected { applied } else { applied + 1 };
					let not_sent = describe_moves(&initial, &change.moves[not_sent_at..]);
					if rejected {
						format!("Saved {done}. Not saved: {not_sent}. {remaining} ready to assign.")
					} else {
						let uncertain = describe_moves(&initial, &change.moves[applied..=applied]);
						format!(
							"Saved {done}. Could not confirm {uncertain}. Not sent: {not_sent}. Reload the month before trying again."
						)
					}
				}
			};
			let reaction = if failure.is_none()
				&& matches!(mode, Write::Apply)
				&& latest.summary.ready_to_assign_minor >= 0
				&& latest.summary.ready_to_assign_minor < initial.summary.ready_to_assign_minor
			{
				Some(if latest.summary.ready_to_assign_minor == 0 {
					Reaction::Celebrate
				} else {
					Reaction::Save
				})
			} else {
				None
			};
			if applied > 0 {
				money.confirmed.try_update(|snapshot| {
					if snapshot.as_ref().is_some_and(|month| {
						month.month == latest.month && month.entity_id == latest.entity_id
					}) {
						*snapshot = Some(latest);
					}
				});
			}
			money
				.history
				.update(|history| history.record(mode, change, applied));
			money.pending.set(None);
			money.progress.set(None);
			let notice = (message, reaction);
			if money.notice.with_untracked(|current| {
				(failure.is_some() || !current.0.is_empty()) && current != &notice
			}) {
				money.notice.set(notice);
			}
		});
	}

	pub(crate) fn undo(&self) {
		if self.pending.with(Option::is_some) || self.read_only {
			return;
		}
		if self.failed.with(Option::is_some) {
			self.failed.set(None);
			self.notice
				.set(("Put back. Nothing changed in your displayed plan.".into(), None));
			return;
		}
		let entry = self.history.with(|history| history.undo.last().cloned());
		if let Some(entry) = entry {
			self.run(entry.reverse(), Write::Undo);
		} else {
			self.notice.set(("Nothing to undo.".into(), None));
		}
	}

	/// Whether [`Self::undo`] and [`Self::redo`] have something to do now,
	/// for the Edit menu: Undo also puts back a change that failed to save.
	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	pub(crate) fn offers(&self) -> (bool, bool) {
		if self.read_only || self.pending.with(Option::is_some) {
			return (false, false);
		}
		let failed = self.failed.with(Option::is_some);
		self.history.with(|history| {
			(
				failed || !history.undo.is_empty(),
				!failed && !history.redo.is_empty(),
			)
		})
	}

	pub(crate) fn redo(&self) {
		if self.blocked() {
			return;
		}
		let entry = self.history.with(|history| history.redo.last().cloned());
		if let Some(entry) = entry {
			self.run(entry, Write::Redo);
		}
	}

	pub(crate) fn toast(&self) -> Element {
		let (message, reaction) = self.notice.get();
		let pending = self.progress.get();
		let undoable = self.history.with(|history| !history.undo.is_empty())
			&& self.failed.with(Option::is_none)
			&& self.pending.with(Option::is_none);
		let undo = self.clone();
		let dismissal = self.notice;
		ledger_layout::notice_with_art(
			message,
			reaction.map(|nest| nest.show("size-11")),
			pending.map(|(done, count)| {
				Text(format!("Saving {done} of {count} changes…")).class("text-sm")
			}),
			undoable.then(|| calm::action("Undo").on_press(move || undo.undo())),
			Box::new(move || dismissal.set(Default::default())),
		)
	}

	pub(crate) fn failure_on(&self, id: &str) -> Option<Element> {
		if self
			.pending
			.with(|edit| edit.as_ref().is_some_and(|edit| edit.touches(id)))
		{
			return Some(
				Text("Saving…")
					.test_id("plan-saving")
					.class("px-3 text-[0.8125rem]")
					.class(TEXT_INK_3),
			);
		}
		let failure = self
			.failed
			.get()
			.filter(|failure| failure.change.touches(id))?;
		let retry = self.clone();
		let undo = self.clone();
		Some(
			View()
				.class("flex-row flex-wrap items-center gap-x-2 px-3")
				.class(TEXT_OVERSPENT_PEN)
				.child(
					Text(if failure.retryable {
						"Not saved."
					} else {
						"Save unconfirmed. Reload this month."
					})
					.class("text-sm"),
				)
				.children(failure.retryable.then(|| {
					calm::action("Try again")
						.on_press(move || retry.run(failure.change.clone(), failure.mode))
				}))
				.child(calm::action("Undo").on_press(move || undo.undo())),
		)
	}

	pub(crate) fn edit(&self, row: &EnvelopeMonth, text: Option<&str>) {
		let Some(id) = row.envelope.id.as_ref() else {
			return;
		};
		if self.read_only || self.failed.with(Option::is_some) {
			return;
		}
		let before = row.allocated_minor;
		let whole = text.is_none();
		let text = text.map(str::to_owned).unwrap_or_else(|| {
			format_minor_units(before, currency_decimals_for_code(&self.currency))
		});
		self.draft.set(Some(Draft {
			id: id.clone(),
			before,
			text,
			whole,
			error: None,
		}));
		self.edit_focus.request();
	}

	pub(crate) fn editing(&self) -> bool {
		self.draft.with(Option::is_some)
	}

	pub(crate) fn is_editing(&self, id: &str) -> bool {
		self.draft
			.with(|draft| draft.as_ref().is_some_and(|draft| draft.id == id))
	}

	pub(crate) fn cancel_edit(&self) -> bool {
		if !self.editing() {
			return false;
		}
		self.draft.set(None);
		true
	}

	fn finish_edit(&self, row: &EnvelopeMonth, ready: i64) -> bool {
		if self.blocked() {
			return false;
		}
		let Some(draft) = self.draft.get_untracked() else {
			return false;
		};
		let decimals = currency_decimals_for_code(&self.currency);
		if draft.text == format_minor_units(draft.before, decimals) {
			self.draft.set(None);
			return true;
		}
		let target = row
			.goal
			.as_ref()
			.and_then(|_| draft.before.checked_add(row.goal_underfunded_minor));
		if let Some(amount) = parse_cell(&draft.text, decimals, draft.before, target, ready) {
			if amount == draft.before {
				self.draft.set(None);
				return true;
			}
			if let Some(transfer) = Transfer::for_assignment(&draft.id, draft.before, amount) {
				self.assign(&row.envelope.name, transfer);
				self.draft.set(None);
				return true;
			}
		}
		self.draft.update(|draft| {
			if let Some(draft) = draft {
				draft.error = Some(format!(
					"“{}” isn’t an amount. Try 120, +50 or =.",
					draft.text.trim()
				));
			}
		});
		false
	}

	pub(crate) fn assign(&self, name: &str, transfer: Transfer) {
		let amount = budget_amount(transfer.minor, &self.currency);
		let label = if transfer.from.is_none() {
			format!("Assigned {amount} to {name}")
		} else {
			format!("Took back {amount} from {name}")
		};
		self.apply(Change {
			label,
			moves: vec![transfer],
		});
	}

	pub(crate) fn nudge(&self, row: &EnvelopeMonth, delta: i64) {
		let Some(transfer) = row.envelope.id.as_deref().and_then(|id| {
			Transfer::for_assignment(
				id,
				row.allocated_minor,
				row.allocated_minor.checked_add(delta)?,
			)
		}) else {
			return;
		};
		self.assign(&row.envelope.name, transfer);
	}

	pub(crate) fn target(&self, row: &EnvelopeMonth) {
		let Some(id) = row.envelope.id.clone() else {
			return;
		};
		let minor = row.goal_underfunded_minor;
		if minor > 0 {
			self.assign(
				&row.envelope.name,
				Transfer {
					from: None,
					to: Some(id),
					minor,
				},
			);
		}
	}

	#[inline]
	pub(crate) fn edit_cell(
		&self,
		row: &EnvelopeMonth,
		month: &BudgetMonth,
		takes_focus: bool,
		on_step: impl Fn(i32, bool) + Send + Sync + Clone + 'static,
	) -> Element {
		self.edit_cell_inner(row, month, takes_focus, std::sync::Arc::new(on_step))
	}

	#[inline(never)]
	fn edit_cell_inner(
		&self,
		row: &EnvelopeMonth,
		month: &BudgetMonth,
		takes_focus: bool,
		on_step: std::sync::Arc<dyn Fn(i32, bool) + Send + Sync>,
	) -> Element {
		let Some(id) = row.envelope.id.as_ref() else {
			return View();
		};
		let value = budget_amount(row.allocated_minor, &self.currency);
		let Some(draft) = self.draft.get().filter(|draft| draft.id == *id) else {
			if self.read_only {
				return calm::one_line(
					value,
					calm::Line::Body,
					&format!("text-end pr-1 {FIGURES}"),
				)
				.class("items-end");
			}
			let this = self.clone();
			let row = row.clone();
			let label = format!(
				"Assigned {value} to {}. Press to change.",
				row.envelope.name
			);
			return Pressable(label)
				.class("min-h-11 justify-center min-[900px]:min-h-9")
				.child(
					calm::one_line(value, calm::Line::Body, &format!("text-end pr-1 {FIGURES}"))
						.class("items-end"),
				)
				.on_press(move || this.edit(&row, None));
		};
		let mut region = View().class("min-w-0 w-full gap-1");
		let ready = month.summary.ready_to_assign_minor;
		let amount = {
			let (reads, writes) = (self.draft, self.draft);
			let (read_id, write_id) = (id.clone(), id.clone());
			NumberField::new(
				&("assigned", id),
				Kind::money(&self.currency, Sign::Relative),
				// Leaving the field can come after the next row's is open.
				move || {
					let draft = reads.try_get_untracked().flatten()?;
					(draft.id == read_id).then_some(draft.text)
				},
				move |text| {
					let _ = writes.try_update(|draft| {
						if let Some(draft) = draft.as_mut().filter(|draft| draft.id == write_id) {
							draft.text = text;
							draft.whole = false;
							draft.error = None;
						}
					});
				},
			)
			.working_from(draft.before)
		};
		let finish = {
			let row = row.clone();
			let this = self.clone();
			let amount = amount.clone();
			move || amount.settle() && this.finish_edit(&row, ready)
		};
		let on_key = {
			let money = self.clone();
			let finish = finish.clone();
			let step = on_step.clone();
			move |key: &KeyPress| {
				let (direction, keep_editing) = match key.key.as_str() {
					"Escape" => {
						money.cancel_edit();
						step(0, false);
						return EventOutcome::Handled;
					}
					"Enter" | "ArrowDown" => (1, false),
					"ArrowUp" => (-1, false),
					"Tab" => (if key.shift { -1 } else { 1 }, true),
					_ => return EventOutcome::Unhandled,
				};
				if finish() {
					step(direction, keep_editing);
				}
				EventOutcome::Handled
			}
		};
		let field = if navigation::table_width() {
			let mut field = amount
				.input(&draft.text, false)
				.aria_label("Assigned amount")
				.test_id("plan-assigned-editor")
				.class("h-11 w-full min-w-0 text-sm")
				.on_key(on_key);
			if takes_focus {
				field = field.focus_on(self.edit_focus);
			}
			field
		} else {
			let submit = {
				let finish = finish.clone();
				let step = on_step.clone();
				move || {
					if finish() {
						step(0, false);
					}
				}
			};
			let done = submit.clone();
			amount
				.pad(
					Pad {
						label: "Assigned amount",
						focus: takes_focus.then_some(self.edit_focus),
						whole: draft.whole,
						..Pad::default()
					},
					&draft.text,
					submit,
					Some(Box::new(done)),
				)
				.test_id("plan-assigned-pad")
				.on_key(on_key)
		};
		let rest = budget_amount(ready.max(0), &self.currency);
		let hint = if row.goal.is_some() {
			let target = budget_amount(
				row.allocated_minor
					.saturating_add(row.goal_underfunded_minor),
				&self.currency,
			);
			format!("= target {target} · r the rest {rest}")
		} else {
			format!("r the rest {rest}")
		};
		let shortcuts = if navigation::table_width() {
			// What a sum comes to takes the hint's line while one is typed.
			Text(amount.preview(&draft.text).unwrap_or(hint))
				.test_id("plan-assigned-hint")
				.class("text-[0.8125rem]")
				.class(TEXT_BALLPOINT)
		} else {
			// The keypad has no letters: the shortcuts are buttons that type
			// the figure they stand for.
			let decimals = currency_decimals_for_code(&self.currency);
			let target = row.goal.is_some().then(|| {
				row.allocated_minor
					.saturating_add(row.goal_underfunded_minor)
			});
			let the_rest = row.allocated_minor.saturating_add(ready.max(0));
			let fill = |label: String, minor: i64| {
				let signal = self.draft;
				let text = format_minor_units(minor, decimals);
				ledger_layout::chip(&label, label.clone(), false, None).on_press(move || {
					signal.update(|draft| {
						if let Some(draft) = draft {
							draft.text = text.clone();
							draft.whole = true;
							draft.error = None;
						}
					})
				})
			};
			View()
				.class("flex-row flex-wrap gap-2")
				.children(target.map(|minor| {
					fill(
						format!("Target {}", budget_amount(minor, &self.currency)),
						minor,
					)
				}))
				.child(fill(format!("All of the rest {rest}"), the_rest))
		};
		region = region.child(field).child(shortcuts);
		if navigation::table_width() {
			region = region.children(amount.problem(&draft.text));
		}
		if let Some(error) = draft.error {
			region = region.child(
				Text(error)
					.role(Role::Alert)
					.class("text-sm")
					.class(TEXT_OVERSPENT_PEN),
			);
		}
		// On a phone the keypad's Done key saves, beside the digits; a
		// hardware keyboard's field keeps its Save.
		let save = navigation::table_width().then(|| {
			calm::action("Save").on_press(move || {
				if finish() {
					on_step(0, false);
				}
			})
		});
		region.child(
			View()
				.class("flex-row justify-end gap-2")
				.children(save)
				.child(plan_inspector::close_button("Cancel edit", {
					let money = self.clone();
					move || {
						money.cancel_edit();
					}
				})),
		)
	}

	pub(crate) fn fill_sheet(&self, month: &BudgetMonth, selection: &Selection) -> Element {
		let moves = fill_plan(month);
		let rows = moves.clone();
		let count = moves.len();
		let total = moves.iter().map(|entry| entry.minor).sum();
		let ready = month.summary.ready_to_assign_minor;
		let code = &month.currency_code;
		let amount = budget_amount(total, code);
		let close = selection.clone();
		let cancel = selection.clone();
		let dismiss = selection.clone();
		let money = self.clone();
		let apply = move || {
			close.close_sheet();
			money.apply(Change {
				label: format!("Filled {count} categories with {amount}"),
				moves: moves.clone(),
			});
		};
		// The preview and execution compile the same deterministic sequence
		// from the same confirmed month, with no write until Fill is pressed.
		let original = plan_table::rows(month).filter(|row| row.goal_underfunded_minor > 0);
		let skipped: Vec<_> = original
			.filter_map(|row| {
				let id = row.envelope.id.as_deref()?;
				let gives = rows
					.iter()
					.find(|entry| entry.to.as_deref() == Some(id))
					.map_or(0, |entry| entry.minor);
				(gives < row.goal_underfunded_minor).then_some(row.envelope.name.as_str())
			})
			.collect();
		let header = View()
			.class("flex-row items-center justify-between gap-2")
			.child(
				Heading(2, "Fill what's needed")
					.class(DISPLAY)
					// A short preview: its title stays small so the page shows above it.
					.class("min-w-0 flex-1 text-2xl leading-8"),
			)
			.child(
				plan_inspector::close_button("Close Fill", move || cancel.close_sheet())
					.id("plan-fill-close"),
			);
		let body = View().class("gap-3")
			.child(Text("Tops up each category short of its target, soonest due first. Nothing moves until you press Fill.").class("text-sm"))
			.children(rows.iter().filter_map(|entry| {
				let row = find_row(month, entry.to.as_deref()?)?;
				Some(calm::data_row(&row.envelope.name, Some(Text(fill_reason(row, entry.minor, code)).class("text-sm")), &budget_amount(entry.minor, code)))
			}))
			.children((!skipped.is_empty()).then(|| Text(format!("Still short after Fill: {}.", skipped.join(", "))).class("text-sm")))
			.child(calm::data_row("Ready to assign", None, &format!("{} → {}", budget_amount(ready, code), budget_amount(ready - total, code))));
		let footer =
			sketch::SketchPrimary(format!(
				"Fill {count} {} · {}",
				if count == 1 { "category" } else { "categories" },
				budget_amount(total, code)
			))
				.on_press(apply.clone());
		plan_inspector::sheet(
			"Fill what's needed",
			ledger_layout::Parts::new(plan_inspector::pane(body))
				.header(header)
				.footer(footer),
			move || dismiss.close_sheet(),
		)
		.initial_focus("plan-fill-close")
		.on_key(move |key| {
			if key.key == "Enter" && (key.meta || key.ctrl) {
				apply();
				EventOutcome::Handled
			} else {
				EventOutcome::Unhandled
			}
		})
	}

	pub(crate) fn take_back(&self, month: &BudgetMonth) {
		let mut spare = month.summary.ready_to_assign_minor.saturating_neg().max(0);
		let mut sources: Vec<_> = plan_table::rows(month)
			.filter(|row| row.available_minor > 0 && row.envelope.id.is_some())
			.collect();
		sources.sort_by_key(|row| std::cmp::Reverse(row.available_minor));
		let mut moves = Vec::new();
		for row in sources {
			if spare == 0 {
				break;
			}
			let minor = row.available_minor.min(spare);
			moves.push(Transfer {
				from: row.envelope.id.clone(),
				to: None,
				minor,
			});
			spare -= minor;
		}
		let details = describe_moves(month, &moves);
		self.apply(Change {
			label: format!("Took back {details}"),
			moves,
		});
	}
}

pub(crate) fn find_row<'a>(month: &'a BudgetMonth, id: &str) -> Option<&'a EnvelopeMonth> {
	month
		.envelopes
		.iter()
		.find(|row| row.envelope.id.as_deref() == Some(id))
}

fn describe_moves(month: &BudgetMonth, moves: &[Transfer]) -> String {
	if moves.is_empty() {
		return "none".into();
	}
	moves
		.iter()
		.map(|entry| {
			let amount = budget_amount(entry.minor, &month.currency_code);
			let name = |id: Option<&str>| {
				id.and_then(|id| find_row(month, id))
					.map_or("Ready to assign", |row| row.envelope.name.as_str())
			};
			match (&entry.from, &entry.to) {
				(None, to) => format!("{amount} to {}", name(to.as_deref())),
				(from, None) => format!("{amount} from {}", name(from.as_deref())),
				(from, to) => {
					format!(
						"{amount} from {} to {}",
						name(from.as_deref()),
						name(to.as_deref())
					)
				}
			}
		})
		.collect::<Vec<_>>()
		.join(", ")
}

pub(crate) fn parse_cell(
	text: &str,
	decimals: u8,
	before: i64,
	target: Option<i64>,
	ready: i64,
) -> Option<i64> {
	let text = text.trim();
	match text.to_ascii_lowercase().as_str() {
		"=" | "t" | "=target" => return target,
		"r" => return before.checked_add(ready.max(0)),
		_ => {}
	}
	evaluate_input(text, decimals, Sign::Relative, before).ok()
}

/// What Fill's amount does for one category, in its parts: the overspend
/// it covers first, then what goes towards the target, so £40 for a
/// category £9.09 overspent never reads as an unexplained figure.
pub(crate) fn fill_reason(row: &EnvelopeMonth, minor: i64, code: &str) -> String {
	let over = row.available_minor.saturating_neg().max(0);
	let target = minor.saturating_sub(over).max(0);
	let reaches = minor >= row.goal_underfunded_minor;
	match (over > 0, target > 0) {
		(true, true) if reaches => format!(
			"Covers {} overspent, then {} to reach its target",
			budget_amount(over, code),
			budget_amount(target, code)
		),
		(true, true) => format!(
			"Covers {} overspent, then {} towards its target",
			budget_amount(over, code),
			budget_amount(target, code)
		),
		(true, false) => format!(
			"Covers {} of the {} overspent",
			budget_amount(minor, code),
			budget_amount(over, code)
		),
		_ if reaches => "Reaches this month's target".to_owned(),
		_ => format!(
			"{} of the {} it still needs",
			budget_amount(minor, code),
			budget_amount(row.goal_underfunded_minor, code)
		),
	}
}

pub(crate) fn fill_plan(month: &BudgetMonth) -> Vec<Transfer> {
	let mut ready = month.summary.ready_to_assign_minor.max(0);
	let last_day = month_date(month.month)
		.and_then(|date| date.checked_add_months(chrono::Months::new(1)))
		.and_then(|date| date.pred_opt());
	let mut needs: Vec<_> = plan_table::rows(month)
		.filter_map(|row| {
			let goal = row.goal.as_ref()?;
			let id = row.envelope.id.as_ref()?;
			(row.goal_underfunded_minor > 0).then(|| {
				let date = goal.target_date.as_deref().and_then(goal_date).or(last_day);
				(date, id, row.goal_underfunded_minor)
			})
		})
		.collect();
	// Stable sorting preserves the server's order for equal due dates.
	needs.sort_by_key(|(date, ..)| *date);
	let mut result = Vec::new();
	for (_, id, short) in needs {
		let minor = ready.min(short);
		if minor == 0 {
			break;
		}
		result.push(Transfer {
			from: None,
			to: Some(id.clone()),
			minor,
		});
		ready -= minor;
	}
	result
}

fn goal_date(date: &str) -> Option<NaiveDate> {
	NaiveDate::parse_from_str(date.get(..10)?, "%Y-%m-%d").ok()
}

fn preview(month: &mut BudgetMonth, transfer: &Transfer) {
	let change = match (&transfer.from, &transfer.to) {
		(None, Some(_)) => transfer.minor,
		(Some(_), None) => -transfer.minor,
		_ => 0,
	};
	month.summary.ready_to_assign_minor =
		month.summary.ready_to_assign_minor.saturating_sub(change);
	month.summary.allocated_minor = month.summary.allocated_minor.saturating_add(change);
	month.summary.available_minor = month.summary.available_minor.saturating_add(change);
	for row in &mut month.envelopes {
		let delta = row
			.envelope
			.id
			.as_deref()
			.map_or(0, |id| transfer.delta(id));
		if delta == 0 {
			continue;
		}
		row.allocated_minor = row.allocated_minor.saturating_add(delta);
		row.available_minor = row.available_minor.saturating_add(delta);
		if let Some(goal) = &row.goal {
			let target = i128::from(goal.amount_minor);
			let assigned = i128::from(row.allocated_minor);
			let short_balance = (target - i128::from(row.available_minor)).max(0);
			let needed = match goal.kind {
				EnvelopeGoalKind::MonthlyFunding => target - assigned,
				EnvelopeGoalKind::TargetBalance => short_balance,
				EnvelopeGoalKind::TargetByDate => {
					let remaining =
						goal.target_date
							.as_deref()
							.and_then(goal_date)
							.map_or(0, |date| {
								i128::from(
									(date.year() - month.month / 100) * 12 + date.month() as i32
										- month.month % 100,
								)
							});
					if remaining > 0 {
						(short_balance + remaining - 1) / remaining - assigned
					} else {
						short_balance
					}
				}
			};
			row.goal_underfunded_minor = needed.clamp(0, i128::from(i64::MAX)) as i64;
		}
	}
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	fn month() -> BudgetMonth {
		let envelope = |id: &str, day: Option<&str>, short: i64, available: i64, hidden: bool| {
			json!({
				"envelope":{"id":id,"entityId":"home","categoryId":"group","name":id,"sortOrder":0,"isHidden":hidden,"createdAt":"now","updatedAt":"now"},
				"goal":{"id":id,"entityId":"home","envelopeId":id,"kind":"targetByDate","amountMinor":100,"targetDate":day,"createdAt":"now","updatedAt":"now"},
				"carryoverMinor":0,"allocatedMinor":0,"activityMinor":0,"availableMinor":available,"goalUnderfundedMinor":short
			})
		};
		serde_json::from_value(json!({
			"entityId":"home","month":202612,"currencyCode":"GBP","categories":[],
			"summary":{"month":202612,"incomeMinor":0,"uncategorizedMinor":0,"fxDifferenceMinor":0,"allocatedMinor":0,"activityMinor":0,"overspentLastMonthMinor":0,"assignedInFutureMinor":0,"readyToAssignMinor":125,"availableMinor":0},
			"envelopes":[
				envelope("later",None,100,300,false),
				envelope("first",Some("2026-12-02T00:00:00.000Z"),80,200,false),
				envelope("second",Some("2026-12-02T00:00:00.000Z"),80,200,false),
				envelope("hidden",Some("2026-12-01T00:00:00.000Z"),80,600,true),
				envelope("over",Some("2026-12-02T00:00:00.000Z"),0,-20,false),
			]
		})).unwrap()
	}

	#[test]
	fn arithmetic_supports_plain_minor_units_relative_values_and_targets() {
		for (input, expected) in [
			("120", Some(12_000)),
			(" +50 ", Some(25_000)),
			("-20", Some(18_000)),
			("−20", Some(18_000)),
			("=target", Some(30_000)),
			("=", Some(30_000)),
			("t", Some(30_000)),
			("r", Some(22_000)),
			("12x", None),
			("1.200", None),
			("l", None),
			("", None),
			("999999999999999999999", None),
		] {
			assert_eq!(
				parse_cell(input, 2, 20_000, Some(30_000), 2000),
				expected,
				"{input}"
			);
		}
		assert_eq!(parse_cell("2.5", 0, 0, None, 0), None);
		assert_eq!(parse_cell("=", 2, 0, None, 0), None);
	}

	#[test]
	fn absolute_assignment_produces_a_reversible_delta() {
		let transfer = Transfer::for_assignment("food", 20_000, 25_000).unwrap();
		assert_eq!(
			transfer,
			Transfer {
				from: None,
				to: Some("food".into()),
				minor: 5000
			}
		);
		assert_eq!(
			Transfer::for_assignment("food", 25_000, 20_000),
			Some(transfer.reverse())
		);
		assert_eq!(Transfer::for_assignment("food", 20_000, 20_000), None);
		assert_eq!(Transfer::for_assignment("food", i64::MIN, i64::MAX), None);
	}

	#[test]
	fn fill_says_what_its_amount_covers() {
		let mut row = month().envelopes[0].clone();
		row.available_minor = -909;
		row.goal_underfunded_minor = 4_000;
		assert_eq!(
			super::fill_reason(&row, 4_000, "GBP"),
			"Covers £9.09 overspent, then £30.91 to reach its target"
		);
		assert_eq!(super::fill_reason(&row, 500, "GBP"), "Covers £5.00 of the £9.09 overspent");
		row.available_minor = 0;
		row.goal_underfunded_minor = 10_000;
		assert_eq!(super::fill_reason(&row, 10_000, "GBP"), "Reaches this month's target");
		assert_eq!(super::fill_reason(&row, 2_500, "GBP"), "£25.00 of the £100.00 it still needs");
	}

	#[test]
	fn fill_uses_due_dates_server_order_and_exact_remainder() {
		let mut month = month();
		let transfers = fill_plan(&month);
		assert_eq!(
			transfers
				.iter()
				.map(|move_| (move_.to.as_deref().unwrap(), move_.minor))
				.collect::<Vec<_>>(),
			vec![("first", 80), ("second", 45)]
		);
		assert_eq!(
			transfers.iter().map(|move_| move_.minor).sum::<i64>(),
			month.summary.ready_to_assign_minor
		);
		assert!(transfers.iter().all(|move_| move_.from.is_none()));
		month.summary.ready_to_assign_minor = -1;
		assert!(fill_plan(&month).is_empty());
	}

	#[test]
	fn cover_prefers_unassigned_money_then_ranks_by_available_balance_stably() {
		assert_eq!(
			crate::components::move_money::cover_sources(&month(), "over"),
			vec![
				(None, 125),
				(Some("later".into()), 300),
				(Some("first".into()), 200),
				(Some("second".into()), 200)
			]
		);
	}

	#[test]
	fn marks_express_balance_and_target_shortfall_independently() {
		let month = month();
		let mut row = month.envelopes[0].clone();
		for (available, short, state) in [
			(-1, 1, MoneyState::Overspent),
			(-1, 0, MoneyState::Overspent),
			(0, 1, MoneyState::NeedsMoney),
			(1, 1, MoneyState::NeedsMoney),
			(0, 0, MoneyState::NothingLeft),
			(1, 0, MoneyState::Funded),
		] {
			row.available_minor = available;
			row.goal_underfunded_minor = short;
			assert_eq!(plan_table::state(&row), state);
		}
		row.activity_minor = -5;
		row.available_minor = 0;
		assert_eq!(plan_table::status(&row, "GBP"), "Paid");
		row.goal = None;
		row.activity_minor = 0;
		assert_eq!(plan_table::status(&row, "GBP"), "Nothing left");
		row.available_minor = 10;
		assert_eq!(plan_table::status(&row, "GBP"), "No target");
	}
}
