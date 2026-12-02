//! A category choice and the ordered writes it makes to a selection.

use leptoskit::native::EventOutcome;
use leptoskit::prelude::*;
use openbudget_serverpod_client::TransactionInput;
use openbudget_serverpod_client::TransactionLineInput;
use openbudget_serverpod_client::TransactionView;

use super::changes::Mutation;
use super::entry::field;
use super::selection;
use super::table::Ledger;
use crate::components::balances::budget_amount;
use crate::components::calm;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::theme::DISPLAY;

type Input = (String, TransactionInput);

#[derive(Clone)]
pub(super) struct Undo {
	pub(super) message: String,
	updates: Vec<Input>,
}

pub(super) fn picker(
	ledger: &Ledger,
	search: RwSignal<String>,
	focus: leptoskit::native::FocusRequest,
	choose: impl Fn(String, String) + Clone + Send + Sync + 'static,
) -> Element {
	let text = search.get();
	let needle = text.trim().to_lowercase();
	let options = ledger.categories.with(|categories| {
		categories
			.iter()
			.filter_map(|category| {
				if !category.name.to_lowercase().contains(&needle) {
					return None;
				}
				Some((category.id.clone()?, category.name.clone()))
			})
			.collect::<Vec<_>>()
	});
	let first = options.first().cloned();
	let use_first = choose.clone();
	View()
		.class("gap-2")
		.child(
			field("Search categories", &text)
				.id("register-category-search")
				.focus_on(focus)
				.on_change(move |value| search.set(value.to_owned()))
				.on_key(move |key| {
					if key.key == "Enter"
						&& let Some((id, name)) = &first
					{
						use_first(id.clone(), name.clone());
						return EventOutcome::Handled;
					}
					EventOutcome::Unhandled
				}),
		)
		.children(
			options
				.is_empty()
				.then(|| Text("No matching categories.").class("text-sm")),
		)
		.children(options.into_iter().map(|(id, name)| {
			let choose = choose.clone();
			calm::action(name.clone()).on_press(move || choose(id.clone(), name.clone()))
		}))
}

pub(super) fn sheet(ledger: &Ledger) -> Element {
	let search = remember(String::new);
	let close = ledger.ctx.clone();
	let back = close.clone();
	let flow = ledger.clone();
	let ids = ledger.checked_ids();
	let label = format!("Recategorise {} transactions", ids.len());
	let body = View()
		.class("gap-2")
		.child(
			View()
				.class("flex-row items-center justify-between")
				.child(Heading(2, label.clone()).class(DISPLAY).class("text-xl"))
				.child(
					ledger_layout::icon_button("Close categories", Icon::Close)
						.on_press(move || back.close_sheet()),
				),
		)
		.child(picker(
			ledger,
			search,
			leptoskit::native::FocusRequest::new(),
			move |id, name| {
				if !flow.busy() {
					run(
						&flow,
						Batch::Assign {
							ids: ids.clone(),
							category: id,
							name,
						},
					);
					flow.ctx.close_sheet();
				}
			},
		));
	ledger_layout::sheet(
		&label,
		"register-categorise",
		ledger_layout::Form::Full,
		ledger_layout::Parts::titled(body),
		move || close.close_sheet(),
	)
	.initial_focus("register-category-search")
}

enum Batch {
	Assign {
		ids: Vec<String>,
		category: String,
		name: String,
	},
	Restore(Vec<Input>),
}

pub(super) fn undo(ledger: &Ledger, undo: Undo) {
	run(ledger, Batch::Restore(undo.updates));
}

fn eligible(row: &TransactionView) -> bool {
	row.transaction.amount_minor < 0
		&& row.transfer_peer.is_none()
		&& !selection::locked(row)
		&& row.lines.len() <= 1
}

async fn read(ledger: &Ledger, id: &str) -> Result<TransactionView, SessionError> {
	if let Some(row) = ledger
		.rows()
		.into_iter()
		.find(|row| row.transaction.id.as_deref() == Some(id))
	{
		return Ok(row);
	}
	ledger
		.ctx
		.session
		.request(|client, token| {
			let id = id.to_owned();
			async move { client.get_transaction(&token, &id).await }
		})
		.await
}

fn run(ledger: &Ledger, batch: Batch) {
	if ledger.busy() {
		return;
	}
	let total = match &batch {
		Batch::Assign { ids, .. } => ids.len(),
		Batch::Restore(updates) => updates.len(),
	};
	if total == 0 {
		return;
	}
	ledger.ctx.memory.update(|state| {
		state.category_batch = Some((0, total));
		state.category_undo = None;
		state.announce(String::new());
	});
	let ledger = ledger.clone();
	tasks::spawn(async move {
		let (targets, assignment) = match batch {
			Batch::Assign {
				ids,
				category,
				name,
			} => {
				(
					ids.into_iter().map(|id| (id, None)).collect::<Vec<_>>(),
					Some((category, name)),
				)
			}
			Batch::Restore(inputs) => {
				(
					inputs
						.into_iter()
						.map(|(id, input)| (id, Some(input)))
						.collect(),
					None,
				)
			}
		};
		let generation = ledger.ctx.session.generation();
		let mut changed = 0;
		let mut moved_minor = 0_i64;
		let mut skipped = 0;
		let mut rejected = 0;
		let mut unconfirmed = 0;
		let mut reverse = Vec::new();
		for (index, (id, restore)) in targets.into_iter().enumerate() {
			if ledger.ctx.session.generation() != generation {
				skipped += total - index;
				break;
			}
			ledger
				.ctx
				.memory
				.update(|state| state.category_batch = Some((index, total)));
			let update = if let Some(input) = restore {
				Some((input, None))
			} else if let Some((category, _)) = &assignment {
				match read(&ledger, &id).await {
					Ok(row)
						if row.transaction.id.as_ref() == Some(&id)
							&& Some(&row.transaction.account_id) == ledger.account.id.as_ref()
							&& eligible(&row) =>
					{
						let before = selection::original_input(&row);
						let mut input = before.clone();
						if let Some(line) = input.lines.first_mut() {
							if line.envelope_id.as_ref() == Some(category) {
								skipped += 1;
								continue;
							}
							line.envelope_id = Some(category.clone());
						} else {
							input.lines.push(TransactionLineInput::new(
								input.amount_minor,
								Some(category.clone()),
							));
						}
						Some((input, Some(before)))
					}
					Ok(_) => {
						skipped += 1;
						None
					}
					Err(_) => {
						rejected += 1;
						None
					}
				}
			} else {
				None
			};
			let Some((input, before)) = update else {
				continue;
			};
			let output = ledger
				.ctx
				.session
				.request(|client, token| {
					let (id, input) = (id.clone(), input.clone());
					async move { client.update_transaction(&token, &id, &input).await }
				})
				.await;
			match output {
				Ok(saved) => {
					changed += 1;
					moved_minor = moved_minor.saturating_add(input.amount_minor.saturating_abs());
					if let Some(before) = before {
						reverse.push((id.clone(), before));
					}
					ledger.apply(&Mutation::Update { id, input }, vec![saved]);
				}
				Err(SessionError::Request(openbudget_serverpod_client::Error::Server {
					status: 400..=499,
					..
				})) => rejected += 1,
				Err(_) => unconfirmed += 1,
			}
		}
		let mut message = match assignment {
			Some((_, name)) => {
				format!(
					"Recategorised {changed} of {total} transactions, {}, to {name}.",
					budget_amount(moved_minor, &ledger.account.currency_code)
				)
			}
			None => format!("Restored categories for {changed} of {total} transactions."),
		};
		if skipped > 0 {
			message.push_str(&format!(" {skipped} kept their category."));
		}
		if rejected > 0 {
			message.push_str(&format!(" Could not change {rejected}."));
		}
		if unconfirmed > 0 {
			message.push_str(&format!(
				" Could not confirm {unconfirmed}. Check the register before trying again."
			));
		}
		ledger.ctx.memory.update(|state| {
			state.category_batch = None;
			state.category_undo = (!reverse.is_empty()).then(|| {
				Undo {
					message: message.clone(),
					updates: reverse,
				}
			});
			state.announce(message);
		});
		ledger.refresh_filter();
	});
}
