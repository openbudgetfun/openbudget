//! Register writes, optimistic rows and session undo.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;

use leptoskit::prelude::*;
use leptoskit::reactive::ArcRwSignal;
use openbudget_api::TransactionInput;
use openbudget_api::TransactionView;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::entry::Draft;
use super::table::Ledger;
use crate::components::calm;
use crate::components::ledger_layout;
use crate::services::register;
use crate::services::session::SessionError;
use crate::services::tasks;

#[derive(Clone, Default)]
pub(crate) struct RegisterMemory(Arc<Mutex<HashMap<String, ArcRwSignal<RegisterState>>>>);

impl RegisterMemory {
	pub(crate) fn has_draft(&self, id: &str) -> bool {
		let state = self
			.0
			.lock()
			.expect("register lock poisoned")
			.get(id)
			.cloned();
		state.is_some_and(|state| state.with(|state| state.draft != Draft::default()))
	}

	pub(crate) fn clear(&self) {
		self.0.lock().expect("register lock poisoned").clear();
	}

	pub(crate) fn keep_drafts_after_expiry(&self) {
		let budgets = self
			.0
			.lock()
			.expect("register lock poisoned")
			.values()
			.cloned()
			.collect::<Vec<_>>();
		for budget in budgets {
			budget.update(|state| {
				state.pending = None;
				state.category_batch = None;
				state.waiting_for_network = false;
			});
		}
	}

	/// Leaves a bank CSV for the budget's import sheet to open with, as a
	/// drop onto the window or the file door hands it over. With `review`,
	/// the sheet goes straight on to its review; without, it opens on the
	/// CSV so its columns can be matched first.
	pub(crate) fn hand_over_csv(&self, entity_id: &str, csv: String, review: bool) {
		self.for_budget(entity_id).update(|state| {
			state.dropped_csv = Some(csv);
			state.review_dropped = review;
		});
	}

	/// Leaves an entry read from a sentence as the budget's draft, which
	/// the add sheet opens with: Jot's "Open the form".
	pub(crate) fn hand_over_entry(&self, entity_id: &str, entry: &super::entry::HandOver) {
		self.for_budget(entity_id).update(|state| {
			state.draft = Draft::from_hand_over(entry);
			state.last_account = Some(entry.account.clone());
		});
	}

	/// The account the budget's last transaction was added to.
	pub(crate) fn last_account(&self, entity_id: &str) -> Option<String> {
		self.for_budget(entity_id)
			.with_untracked(|state| state.last_account.clone())
	}

	pub(super) fn for_budget(&self, id: &str) -> ArcRwSignal<RegisterState> {
		self.0
			.lock()
			.expect("register lock poisoned")
			.entry(id.to_owned())
			.or_default()
			.clone()
	}
}

#[derive(Clone, Default)]
pub(super) struct RegisterState {
	pub(super) draft: Draft,
	pub(super) last_account: Option<String>,
	notice: String,
	notice_has_undo: bool,
	cover: Option<(String, crate::routes::Plan)>,
	pub(super) dropped_csv: Option<String>,
	/// Whether the import sheet starts its review of `dropped_csv` at once.
	pub(super) review_dropped: bool,
	pub(super) category_batch: Option<(usize, usize)>,
	pub(super) category_undo: Option<super::categorise::Undo>,
	pub(super) sheet_opener: Option<(String, leptoskit::native::FocusRequest)>,
	waiting_for_network: bool,
	pending: Option<Pending>,
	undo: Vec<Change>,
}

#[derive(Clone)]
pub(super) enum Mutation {
	Account(super::account::Restore),
	Transfer {
		id: Option<String>,
		input: openbudget_api::TransferInput,
	},
	Update {
		id: String,
		input: TransactionInput,
	},
	Status {
		ids: Vec<String>,
		status: openbudget_api::ClearanceStatus,
	},
	Create(TransactionInput),
	Delete(String),
	/// Sets or clears the flag on every listed row in one call.
	Flag {
		ids: Vec<String>,
		flag: Option<openbudget_api::TransactionFlag>,
	},
	/// Several changes sent one after another, undone together: deleting
	/// the checked rows, and restoring each row's own flag.
	Batch(Vec<Mutation>),
}

impl RegisterState {
	/// The message the register last announced, empty when there is none.
	pub(super) fn notice(&self) -> &str {
		&self.notice
	}

	pub(super) fn announce(&mut self, notice: String) {
		self.notice = notice;
		self.notice_has_undo = false;
		self.cover = None;
	}

	pub(super) fn record_account_undo(
		&mut self,
		restore: super::account::Restore,
		message: String,
	) {
		self.undo.push(Change {
			mutation: Mutation::Account(restore),
			inverse: None,
			preview: None,
			message,
			submitted: None,
			cover: None,
		});
		if self.undo.len() > 50 {
			self.undo.remove(0);
		}
		self.notice_has_undo = true;
	}
}

#[derive(Clone)]
pub(super) struct Change {
	pub(super) mutation: Mutation,
	pub(super) inverse: Option<Mutation>,
	pub(super) preview: Option<TransactionView>,
	pub(super) message: String,
	pub(super) submitted: Option<Draft>,
	pub(super) cover: Option<crate::routes::Plan>,
}

#[derive(Clone)]
struct Pending {
	change: Change,
	failed: bool,
	undoing: bool,
}

impl Ledger {
	pub(super) fn busy(&self) -> bool {
		self.ctx
			.memory
			.with(|state| state.pending.is_some() || state.category_batch.is_some())
	}

	pub(super) fn notice(&self) -> Element {
		let signal = self.ctx.memory.clone();
		let undo = self.clone();
		let (message, can_undo, cover, batch, waiting) = signal.with(|state| {
			(
				state.notice.clone(),
				state.pending.is_none()
					&& state.category_batch.is_none()
					&& (state.notice_has_undo
						|| state
							.category_undo
							.as_ref()
							.is_some_and(|undo| undo.message == state.notice)),
				state
					.cover
					.as_ref()
					.filter(|(message, _)| message == &state.notice)
					.map(|(_, cover)| cover.clone()),
				state.category_batch,
				state.waiting_for_network,
			)
		});
		let recovery = signal.with(|state| {
			state.pending.as_ref().is_some_and(|pending| {
				pending.failed
					&& pending.change.preview.is_none()
					&& !matches!(
						pending.change.mutation,
						Mutation::Status { .. } | Mutation::Flag { .. }
					)
			})
		});
		let navigation = self.ctx.navigation.clone();
		let actions = View()
			.class("flex-row flex-wrap items-center gap-x-2")
			.children(can_undo.then(|| calm::action("Undo").on_press(move || undo.undo())))
			.children(cover.map(|cover| {
				calm::action("Cover it").on_press(move || navigation.navigate(cover.clone()))
			}));
		ledger_layout::notice(
			message,
			waiting
				.then(|| calm::status("Offline · 1 change waiting"))
				.or_else(|| {
					batch
						.map(|(done, total)| {
							calm::status(format!("Recategorising {done} of {total}…"))
						})
						.or_else(|| recovery.then(|| self.recovery_buttons()))
				}),
			(!actions.children.is_empty()).then_some(actions),
			move || signal.update(|state| state.announce(String::new())),
		)
	}

	/// Whether [`Self::undo`] has something to undo now, for the Edit menu.
	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	pub(super) fn can_undo(&self) -> bool {
		!self.busy()
			&& self.ctx.memory.with(|state| {
				let bulk = state
					.category_undo
					.as_ref()
					.is_some_and(|undo| undo.message == state.notice);
				bulk || (state.pending.is_none() && !state.undo.is_empty())
			})
	}

	pub(super) fn undo(&self) {
		if self.busy() {
			return;
		}
		let bulk = self.ctx.memory.with_untracked(|state| {
			state
				.category_undo
				.as_ref()
				.filter(|undo| undo.message == state.notice)
				.cloned()
		});
		if let Some(undo) = bulk {
			super::categorise::undo(self, undo);
			return;
		}
		let change = self.ctx.memory.with_untracked(|state| {
			state
				.pending
				.is_none()
				.then(|| state.undo.last().cloned())
				.flatten()
		});
		if let Some(change) = change {
			self.run(change, true);
		}
	}

	pub(super) fn optimistic(
		&self,
		mut rows: std::sync::Arc<Vec<TransactionView>>,
	) -> std::sync::Arc<Vec<TransactionView>> {
		let pending = self.ctx.memory.with(|state| state.pending.clone());
		let Some(Pending { change, failed, .. }) = pending else {
			return rows;
		};
		let rows_mut = std::sync::Arc::make_mut(&mut rows);
		match change.mutation {
			Mutation::Delete(id) if !failed => {
				rows_mut.retain(|row| row.transaction.id.as_ref() != Some(&id))
			}
			Mutation::Status { ids, status } => {
				for row in rows_mut.iter_mut() {
					if row
						.transaction
						.id
						.as_ref()
						.is_some_and(|id| ids.contains(id))
					{
						row.transaction.status = Some(super::selection::status_value(status));
					}
				}
			}
			Mutation::Create(_) | Mutation::Update { .. } => {
				if let Some(preview) = change
					.preview
					.filter(|row| Some(&row.transaction.account_id) == self.account.id.as_ref())
				{
					if let Some(match_row) = rows_mut
						.iter_mut()
						.find(|row| row.transaction.id == preview.transaction.id)
					{
						*match_row = preview;
					} else {
						rows_mut.insert(0, preview);
					}
				}
			}
			Mutation::Flag { ids, flag } => flag_rows(rows_mut, &ids, flag),
			Mutation::Batch(parts) => {
				for part in parts {
					match part {
						Mutation::Delete(id) if !failed => {
							rows_mut.retain(|row| row.transaction.id.as_ref() != Some(&id))
						}
						Mutation::Flag { ids, flag } => flag_rows(rows_mut, &ids, flag),
						_ => {}
					}
				}
			}
			Mutation::Delete(_) | Mutation::Transfer { .. } | Mutation::Account(_) => {}
		}
		rows
	}

	pub(super) fn pending_feedback(&self, id: &str) -> Option<Element> {
		let pending = self.ctx.memory.with(|state| state.pending.clone())?;
		let touches = match &pending.change.mutation {
			Mutation::Status { ids, .. } | Mutation::Flag { ids, .. } => {
				ids.iter().any(|key| key == id)
			}
			_ => {
				pending
					.change
					.preview
					.as_ref()
					.and_then(|row| row.transaction.id.as_deref())
					== Some(id)
			}
		};
		if !touches {
			return None;
		}
		if !pending.failed {
			return Some(
				Text("Saving…")
					.test_id("plan-saving")
					.class("px-4 text-[0.8125rem]"),
			);
		}

		Some(
			View()
				.class("flex-row flex-wrap items-center gap-2 px-4")
				.child(Text("Not saved.").class("text-sm"))
				.child(self.recovery_buttons()),
		)
	}

	fn recovery_buttons(&self) -> Element {
		let retry = self.clone();
		let signal = self.ctx.memory.clone();
		View()
			.class("flex-row flex-wrap gap-x-2")
			.child(calm::action("Try again").on_press(move || {
				let failed = retry
					.ctx
					.memory
					.with_untracked(|state| state.pending.clone());
				if let Some(failed) = failed.filter(|pending| pending.failed) {
					retry.ctx.memory.update(|state| state.pending = None);
					retry.run(failed.change, failed.undoing);
				}
			}))
			.child(calm::action("Undo").on_press(move || {
				signal.update(|state| {
					state.pending = None;
					state.announce("Undone. The register is back as it was.".into());
				})
			}))
	}

	pub(super) fn commit(&self, change: Change) {
		self.run(change, false);
	}

	fn run(&self, change: Change, undoing: bool) {
		if self
			.ctx
			.memory
			.with_untracked(|state| state.pending.is_some() || state.category_batch.is_some())
		{
			return;
		}
		self.ctx.memory.update(|state| {
			state.pending = Some(Pending {
				change: change.clone(),
				failed: false,
				undoing,
			});
			state.announce(String::new());
			state.cover = None;
		});
		let ledger = self.clone();
		let generation = ledger.ctx.session.generation();
		tasks::spawn(async move {
			let session = &ledger.ctx.session;
			let queued = wait_for_network(|| {
				ledger
					.ctx
					.memory
					.update(|state| state.waiting_for_network = true)
			})
			.await;
			if queued {
				ledger
					.ctx
					.memory
					.update(|state| state.waiting_for_network = false);
			}
			// An expired session opens the sign-in sheet over the register;
			// the draft stays, and the change is not sent again by itself.
			if session.generation() != generation {
				return;
			}
			let result = match change.mutation.clone() {
				Mutation::Batch(parts) => {
					let total = parts.len();
					let mut rows = Vec::new();
					let mut failure = None;
					for (done, part) in parts.into_iter().enumerate() {
						match send(&ledger, generation, part).await {
							Ok(mut sent) => rows.append(&mut sent),
							Err(error) => {
								failure = Some((done, error));
								break;
							}
						}
					}
					match failure {
						// Some of the rows changed before one failed: the
						// register is read again rather than offering to
						// send the whole batch twice.
						Some((done, _)) if done > 0 => {
							if session.generation() != generation {
								return;
							}
							ledger.ctx.memory.update(|state| {
								state.pending = None;
								state
									.announce(En.register_batch_partial(done as i64, total as i64));
							});
							ledger.load(false);
							ledger.refresh_balances();
							return;
						}
						Some((_, error)) => Err(error),
						None => Ok(rows),
					}
				}
				mutation => send(&ledger, generation, mutation).await,
			};
			// An expired session opens the sign-in sheet over the register;
			// the draft stays, and the change is not sent again by itself.
			if session.generation() != generation {
				return;
			}
			let result = match result {
				Ok(result) => result,
				Err(error) => {
					ledger.mark_failure(error);
					return;
				}
			};
			let mut inverse = change.inverse;
			if matches!(
				change.mutation,
				Mutation::Create(_) | Mutation::Transfer { id: None, .. }
			) && inverse.is_none()
			{
				inverse = result
					.first()
					.and_then(|row| row.transaction.id.clone())
					.map(Mutation::Delete);
			}
			let undo_message = if matches!(&change.mutation, Mutation::Batch(parts) if parts.iter().all(|part| matches!(part, Mutation::Delete(_))))
			{
				En.register_restored_many().to_owned()
			} else if matches!(change.mutation, Mutation::Delete(_)) {
				if matches!(inverse, Some(Mutation::Transfer { .. })) {
					"Restored as a new transfer.".into()
				} else {
					"Restored as a new transaction.".into()
				}
			} else {
				format!("Undone: {}", change.message)
			};
			let inverse_preview = result.first().cloned().or(change.preview);
			ledger.apply(&change.mutation, result);
			ledger.ctx.memory.update(|state| {
				state.pending = None;
				let message = if queued {
					format!("Back online. Sent 1 change. {}", change.message)
				} else {
					change.message.clone()
				};
				state.announce(message.clone());
				state.cover = change.cover.map(|cover| (message, cover));
				if change.submitted.as_ref() == Some(&state.draft) {
					state.draft = Draft::default();
				}
				if undoing {
					state.undo.pop();
				} else if let Some(mutation) = inverse {
					state.notice_has_undo = true;
					state.undo.push(Change {
						mutation,
						inverse: None,
						preview: inverse_preview,
						message: undo_message,
						submitted: None,
						cover: None,
					});
					if state.undo.len() > 50 {
						state.undo.remove(0);
					}
				}
			});
			ledger.refresh_balances();
			ledger.refresh_filter();
		});
	}

	fn mark_failure(&self, error: SessionError) {
		let uncertain = matches!(
			error,
			SessionError::Request(
				openbudget_api::Error::Transport
					| openbudget_api::Error::InvalidPayload
			)
		);
		self.ctx.memory.update(|state| {
			if let Some(pending) = &mut state.pending {
				pending.failed = !uncertain;
				if uncertain {
					state.pending = None;
				}
			}
			state.announce(if uncertain {
				"Save unconfirmed. Check the register before trying again. Your draft is kept."
					.into()
			} else {
				"Not saved. Try again, or undo it.".into()
			});
		});
	}
}

/// Sends one change and returns the rows the server wrote.
async fn send(
	ledger: &Ledger,
	generation: u64,
	mutation: Mutation,
) -> Result<Vec<TransactionView>, SessionError> {
	let session = &ledger.ctx.session;
	match mutation {
		Mutation::Account(restore) => {
			super::account::restore(&ledger.ctx, restore)
				.await
				.map(|()| Vec::new())
		}
		Mutation::Transfer { id, input } => {
			session
				.request(move |client, token| {
					let (id, input) = (id.clone(), input.clone());
					async move {
						if let Some(id) = id {
							client.update_transfer(&token, &id, &input).await
						} else {
							client.create_transfer(&token, &input).await
						}
					}
				})
				.await
				.map(Vec::from)
		}
		Mutation::Create(input) => {
			register::save(session, generation, input)
				.await
				.map(|row| vec![row])
		}
		Mutation::Update { id, input } => {
			session
				.request(move |client, token| {
					let (id, input) = (id.clone(), input.clone());
					async move { client.update_transaction(&token, &id, &input).await }
				})
				.await
				.map(|row| vec![row])
		}
		Mutation::Status { ids, status } => {
			session
				.request(move |client, token| {
					let ids = ids.clone();
					async move {
						let ids: Vec<_> = ids.iter().map(String::as_str).collect();
						client.set_transaction_status(&token, &ids, status).await
					}
				})
				.await
				.map(|_| Vec::new())
		}
		Mutation::Flag { ids, flag } => {
			session
				.request(move |client, token| {
					let ids = ids.clone();
					async move {
						let ids: Vec<_> = ids.iter().map(String::as_str).collect();
						client.set_transaction_flag(&token, &ids, flag).await
					}
				})
				.await
				.map(|_| Vec::new())
		}
		Mutation::Delete(id) => {
			session
				.request(move |client, token| {
					let id = id.clone();
					async move { client.delete_transaction(&token, &id).await }
				})
				.await
				.map(|()| Vec::new())
		}
		// Batches are sent part by part by `Ledger::run`, never nested.
		Mutation::Batch(_) => Ok(Vec::new()),
	}
}

pub(super) fn flag_rows(
	rows: &mut [TransactionView],
	ids: &[String],
	flag: Option<openbudget_api::TransactionFlag>,
) {
	for row in rows.iter_mut() {
		if row
			.transaction
			.id
			.as_ref()
			.is_some_and(|id| ids.contains(id))
		{
			row.transaction.flag = flag;
		}
	}
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
async fn wait_for_network(waiting: impl FnOnce()) -> bool {
	use std::cell::RefCell;

	use crate::navigation::WindowListener;

	let Some(window) = web_sys::window() else {
		return false;
	};
	let online = || window.navigator().on_line();
	if online() {
		return false;
	}
	waiting();
	let (send, receive) = futures::channel::oneshot::channel();
	let send = RefCell::new(Some(send));
	let listener = WindowListener::new("online", move |_| {
		if let Some(send) = send.take() {
			let _ = send.send(());
		}
	});
	if !online() {
		let _ = receive.await;
	}
	listener.remove();
	true
}

#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
async fn wait_for_network(_waiting: impl FnOnce()) -> bool {
	false
}
