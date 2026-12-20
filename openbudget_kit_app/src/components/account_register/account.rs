//! Account settings and opening balances.

use leptoskit::native::EventOutcome;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use openbudget_api::Account;
use openbudget_api::AccountBalanceSource;
use openbudget_api::AccountKind;
use openbudget_api::CreateAccount;
use openbudget_api::UpdateAccount;

use super::Context;
use super::table;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::routes::Accounts;
use crate::services::tasks;
use crate::components::balances::budget_amount;
use crate::theme::FIGURES;
use leptoskit_skribble::ink::tone_class;

/// A field in this sheet: drawn in the same hand as the rest of the app's
/// forms, with an example in place of a repeated label.
fn field(label: &str, value: &str) -> Element {
	let example = match label {
		"Account name" => "e.g. Joint current",
		"Opening balance" => "0.00",
		"Currency code" => "GBP",
		other => other,
	};
	TextInput()
		.aria_label(label.to_owned())
		.value(value.to_owned())
		.placeholder(example.to_owned())
}

fn labeled(label: &str, field: Element) -> Element {
	crate::components::sketch::labeled_editor(label, field, 17 + label.len() as i64)
}

/// Why the account's controls wait while it saves.
const SAVING: &str = "Saving the account…";

const KINDS: [(AccountKind, &str, &str); 4] = [
	(AccountKind::Checking, "Current account", "Everyday money you spend from"),
	(AccountKind::Savings, "Savings", "Money set aside for later"),
	(AccountKind::Cash, "Cash", "Notes and coins in your pocket"),
	(AccountKind::CreditCard, "Credit card", "What you owe, paid off from your budget"),
];

#[derive(Clone)]
struct Draft {
	name: String,
	currency: String,
	kind: AccountKind,
	balance: String,
	day: String,
}

#[derive(Clone)]
enum Save {
	Create {
		draft: Draft,
		balance: i64,
		date: String,
	},
	Rename {
		id: String,
		name: String,
	},
	Close {
		id: String,
		reopen: bool,
	},
}

#[derive(Clone)]
pub(super) enum Restore {
	Name { id: String, name: String },
	Closed { id: String, was_closed: bool },
}

pub(super) async fn restore(
	ctx: &Context,
	restore: Restore,
) -> Result<(), crate::services::session::SessionError> {
	let details = ctx
		.session
		.request(|client, token| {
			let restore = restore.clone();
			async move {
				match restore {
					Restore::Name { id, name } => {
						let mut input = UpdateAccount::new(&id);
						input.name = Some(&name);
						client.update_account(&token, &input).await
					}
					Restore::Closed {
						id,
						was_closed: true,
					} => client.close_account(&token, &id).await,
					Restore::Closed {
						id,
						was_closed: false,
					} => client.reopen_account(&token, &id).await,
				}
			}
		})
		.await?;
	ctx.accounts.update(details.account);
	Ok(())
}

fn run(ctx: &Context, action: Save, busy: RwSignal<bool>, error: RwSignal<String>) {
	if busy.get_untracked() || ctx.accounts.is_loading() {
		return;
	}
	let ctx = ctx.clone();
	let previous = match &action {
		Save::Rename { id, .. } | Save::Close { id, .. } => {
			match ctx.accounts.state() {
				crate::services::budget_accounts::AccountsState::Ready(accounts) => {
					accounts
						.into_iter()
						.find(|account| account.id.as_ref() == Some(id))
				}
				_ => None,
			}
		}
		Save::Create { .. } => None,
	};
	busy.set(true);
	error.set(String::new());
	tasks::spawn(async move {
		let generation = ctx.session.generation();
		let result = ctx
			.session
			.request(|client, token| {
				let entity = ctx.route.entity_id.clone();
				let action = action.clone();
				async move {
					match action {
						Save::Create {
							draft,
							balance,
							date,
						} => {
							client
								.create_account(
									&token,
									&CreateAccount {
										entity_id: &entity,
										name: draft.name.trim(),
										kind: draft.kind,
										currency_code: &draft.currency,
										balance_source: Some(AccountBalanceSource::Transactions),
										on_budget: Some(true),
										opening_balance_minor: Some(balance),
										opening_date: Some(&date),
										institution_id: None,
										note: None,
									},
								)
								.await
						}
						Save::Rename { id, name } => {
							let mut input = UpdateAccount::new(&id);
							input.name = Some(name.trim());
							client.update_account(&token, &input).await
						}
						Save::Close { id, reopen: true } => {
							client.reopen_account(&token, &id).await
						}
						Save::Close { id, reopen: false } => {
							client.close_account(&token, &id).await
						}
					}
				}
			})
			.await;
		if ctx.session.generation() != generation {
			return;
		}
		let _ = busy.try_set(false);
		let Ok(details) = result else {
			let _ = error
				.try_set("Could not save the account. Your changes are kept. Try again.".into());
			return;
		};
		let account = details.account;
		let name = account.name.clone();
		let id = account.id.clone();
		let message = match action {
			Save::Create { .. } => {
				ctx.accounts.add(account);
				format!("Added {name}.")
			}
			Save::Rename { .. } => {
				ctx.accounts.update(account);
				format!("Renamed the account to {name}.")
			}
			Save::Close { reopen, .. } => {
				ctx.accounts.update(account);
				format!("{} {name}.", if reopen { "Reopened" } else { "Closed" })
			}
		};
		let undo = previous.and_then(|previous| {
			let id = previous.id?;
			match &action {
				Save::Rename { .. } => {
					let message = format!("Restored the account name {}.", previous.name);
					Some((
						Restore::Name {
							id,
							name: previous.name,
						},
						message,
					))
				}
				Save::Close { .. } => {
					let was_closed = previous.closed_at.is_some();
					Some((
						Restore::Closed { id, was_closed },
						format!(
							"{} {}.",
							if was_closed { "Closed" } else { "Reopened" },
							previous.name,
						),
					))
				}
				Save::Create { .. } => None,
			}
		});
		ctx.memory.update(|state| {
			state.announce(message);
			if let Some((restore, message)) = undo {
				state.record_account_undo(restore, message);
			}
		});
		if ctx.navigation.current() == ctx.route.clone().into() {
			if matches!(action, Save::Create { .. }) {
				// A new account made for a CSV the file door recognised goes
				// on to that CSV's import review.
				let importing = ctx
					.memory
					.with_untracked(|state| state.dropped_csv.is_some());
				let sheet = if ctx.route.sheet.as_deref() == Some("add") {
					Some("add".into())
				} else if importing {
					Some("import".into())
				} else {
					None
				};
				ctx.navigation.replace(Accounts {
					initial_account_id: id,
					sheet,
					..Accounts::new(&ctx.route.entity_id)
				});
			} else {
				ctx.close_sheet();
			}
		}
	});
}

/// The new account as its card will look on the overview, drawn as the
/// form fills in: its colour, name, kind and opening balance.
fn preview(draft: &Draft, code: &str, balance: Option<i64>) -> Element {
	let name = draft.name.trim();
	let name = if name.is_empty() { "New account" } else { name };
	let kind = KINDS
		.iter()
		.find(|(kind, ..)| *kind == draft.kind)
		.map_or("Account", |(_, name, _)| *name);
	let hue = crate::theme::hue_for(name);
	let on = crate::theme::OPENBUDGET.on(hue.wash);
	let figure = openbudget_money::currency_for_code(code)
		.map(|_| openbudget_money::format_minor_for_code(balance.unwrap_or(0), code))
		.unwrap_or_default();
	View()
		.class("gap-1 pt-1")
		.test_id("register-account-preview")
		.aria_label(format!("Preview: {name}, {kind}, {figure}"))
		.child(
			Text("How it will look")
				.aria_hidden(true)
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		)
		.child(crate::components::sketch::sticker(
			hue,
			67,
			View()
				.aria_hidden(true)
				.class("flex-row items-center gap-3 px-3 py-2")
				.child(
					Text(name.chars().next().unwrap_or('N').to_uppercase().to_string())
						.class("size-8 shrink-0 rounded-[10px] border-2 text-center text-base font-bold leading-7")
						.class(tone_class("border", hue.pen))
						.class(tone_class("text", hue.pen)),
				)
				.child(
					View()
						.class("min-w-0 flex-1")
						.child(
							Text(name.to_owned())
								.class("min-w-0 truncate text-base font-semibold")
								.class(tone_class("text", on)),
						)
						.child(Text(kind.to_owned()).class("text-sm").class(tone_class("text", on))),
				)
				.child(
					Text(figure)
						.class(FIGURES)
						.class("shrink-0 text-xl")
						.class(tone_class("text", on)),
				),
		))
}

pub(super) fn sheet(ctx: &Context, account: Option<&Account>) -> Element {
	let default_currency = ctx
		.session
		.budget_entity(&ctx.route.entity_id)
		.map_or_else(String::new, |entity| entity.base_currency_code);
	let scope = (
		ctx.session.generation(),
		&ctx.route.entity_id,
		account.and_then(|account| account.id.as_deref()),
	);
	let draft = remember_keyed(&scope, || {
		Draft {
			name: account.map_or_else(String::new, |account| account.name.clone()),
			currency: default_currency,
			kind: AccountKind::Checking,
			balance: String::new(),
			day: crate::services::initial_date(),
		}
	});
	let busy = remember_keyed(&scope, || false);
	let error = remember_keyed(&scope, String::new);
	let current = draft.get();
	let calendar = crate::components::calendar::DatePicker::new(&scope);
	if account.is_none() {
		if let Some(picker) = calendar.render_optional(
			"Choose opening date",
			table::date(&current.day),
			move |chosen| draft.update(|draft| draft.day = chosen.to_string()),
		) {
			#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
			crate::navigation::on_system_back(move || calendar.dismiss());
			return ledger_layout::sheet(
				"Choose opening date",
				"register-account-date",
				ledger_layout::Form::Fit,
				ledger_layout::pane(picker),
				move || {
					calendar.dismiss();
				},
			);
		}
	}
	let close = ctx.clone();
	let close_button = close.clone();
	let new_for_spending = ctx.route.sheet.as_deref() == Some("add");
	let heading = if account.is_some() {
		"Account settings"
	} else if new_for_spending {
		"Add a spending account"
	} else {
		"Add account"
	};
	let mut form = View()
		.class("gap-3")
		.child(
			View()
				.class("flex-row items-center justify-between")
				.child(calm::sheet_title(heading))
				.child(
					ledger_layout::icon_button("Close account settings", Icon::Close)
						.unavailable(busy.get().then_some(SAVING))
						.on_press(move || close_button.close_sheet()),
				),
		)
		.children(account.is_none().then(|| super::plaid::entry(ctx)))
		.child(labeled(
			"Account name",
			field("Account name", &current.name)
				.unavailable(busy.get().then_some(SAVING))
				.on_change(move |value| draft.update(|draft| draft.name = value.to_owned())),
		));
	let action;
	let reason;
	let mut closing = None;
	if let Some(account) = account {
		action = account
			.id
			.clone()
			.filter(|_| !current.name.trim().is_empty() && current.name != account.name)
			.map(|id| {
				Save::Rename {
					id,
					name: current.name.clone(),
				}
			});
		// Renaming waits for a changed name; an untouched name says nothing.
		reason = action
			.is_none()
			.then(|| "Enter a new account name.".into())
			.filter(|_| current.name != account.name);
		let reopen = account.closed_at.is_some();
		let label = if reopen {
			"Reopen account"
		} else {
			"Close account"
		};
		if let Some(id) = account.id.clone() {
			let flow = ctx.clone();
			let can_close = reopen || account.balance_minor == 0;
			let kind = calm::account_kind_name(&account.kind);
			// The account itself, in its own colour, as on the overview.
			let hue = crate::theme::hue_for(&account.name);
			let on = crate::theme::OPENBUDGET.on(hue.wash);
			let facts = crate::components::sketch::sticker(
				hue,
				61,
				View()
					.class("gap-1 px-4 pt-3 pb-4")
					.child(
						Text(format!("{kind} · {}", account.currency_code))
							.class("text-sm font-semibold")
							.class(tone_class("text", on)),
					)
					.child(
						Text(crate::components::balances::account_figure(
							&account.kind,
							account.balance_minor,
							&account.currency_code,
						))
						.class(FIGURES)
						.class("text-3xl font-bold")
						.class(tone_class("text", on)),
					)
					.child(
						Text(if account.on_budget {
							"Spends from this budget"
						} else {
							"Tracked outside the budget"
						})
						.class("text-sm")
						.class(tone_class("text", on)),
					),
			);
			let danger = crate::theme::CORAL;
			let heading = if reopen {
				"Reopen this account"
			} else {
				"Close this account"
			};
			let moving = ctx.clone();
			let money = budget_amount(account.balance_minor.saturating_abs(), &account.currency_code);
			let control = if can_close {
				calm::action(label)
					.class("self-start")
					.class(tone_class("text", danger.pen))
					.unavailable(busy.get().then_some(SAVING))
					.on_press(move || {
						run(
							&flow,
							Save::Close {
								id: id.clone(),
								reopen,
							},
							busy,
							error,
						)
					})
			} else {
				// The way to close it is to move the money out first.
				ledger_layout::quiet_action("Move the balance", Icon::Transfer)
					.class("self-start")
					.unavailable(busy.get().then_some(SAVING))
					.on_press(move || {
						let route = crate::routes::Accounts {
							txn: None,
							..moving.route.clone()
						}
						.with_sheet("transfer");
						moving.navigation.navigate(route);
					})
			};
			closing = Some(
				View()
					.class("mt-4 gap-2 rounded-lg border-2 px-3 py-3")
					.class(tone_class("border", danger.pen))
					.child(
						Text(heading)
							.role(Role::Heading)
							.class("text-base font-bold")
							.class(tone_class("text", danger.pen)),
					)
					.child(
						Text(if reopen {
							"Reopening puts this account back in your lists and lets you add to it again."
								.to_owned()
						} else if can_close {
							"Closing keeps its history but hides it from your lists. You can reopen it later."
								.to_owned()
						} else {
							// Why an account with money in it cannot close yet.
							if account.balance_minor < 0 {
								format!("To close {}, pay off the {money} it owes first.", account.name)
							} else {
								format!(
									"To close {}, move its {money} to another account first.",
									account.name
								)
							}
						})
						.class("text-sm"),
					)
					.child(control)
			);
			form = form.child(facts);
		}
	} else {
		let code = openbudget_money::normalize_currency_code(&current.currency);
		let balance = if current.balance.trim().is_empty() {
			Some(0)
		} else {
			openbudget_money::parse_money_input(
				&current.balance,
				openbudget_money::currency_decimals_for_code(&code),
				true,
			)
		};
		let date = table::date(&current.day).map(table::wire_day);
		reason = if current.name.trim().is_empty() {
			Some("Name the account to save it.".into())
		} else if openbudget_money::currency_for_code(&code).is_none() {
			Some("Enter a supported currency code.".into())
		} else if balance.is_none() {
			Some("Enter a valid opening balance.".into())
		} else if date.is_none() {
			Some("Choose an opening date.".into())
		} else {
			None
		};
		action = if reason.is_none() {
			balance.zip(date).map(|(balance, date)| {
				Save::Create {
					draft: Draft {
						currency: code.clone(),
						..current.clone()
					},
					balance,
					date,
				}
			})
		} else {
			None
		};
		form = form
			.child(
				View()
					.class("gap-1")
					.child(Text("Account type").class("text-base font-semibold"))
					.child(calm_forms::choice_group(
						"Account type",
						KINDS.map(|(kind, name, detail)| {
							calm_forms::choice_detail(name, detail, current.kind == kind)
								.on_press(move || draft.update(|draft| draft.kind = kind))
						}),
					)),
			)
			.child(labeled(
				"Currency code",
				field("Currency code", &current.currency)
					.unavailable(busy.get().then_some(SAVING))
					.on_change(move |value| {
						draft.update(|draft| draft.currency = value.to_owned())
					}),
			))
			.child(labeled(
				"Opening balance",
				field("Opening balance", &current.balance)
					.placeholder(&format!(
						"{}0.00",
						openbudget_money::currency_for_code(&code)
							.map(|currency| currency.symbol.to_string())
							.unwrap_or_default()
					))
					.keyboard(calm_forms::amount_keyboard(&code))
					.unavailable(busy.get().then_some(SAVING))
					.on_change(move |value| draft.update(|draft| draft.balance = value.to_owned())),
			))
			.child(calm_forms::required_date_picker(
				calendar,
				"Opening date",
				table::date(&current.day),
			))
			.child(preview(&current, &code, balance));
	}
	let ready = action.is_some();
	let ctx = ctx.clone();
	let save = std::sync::Arc::new(move || {
		if let Some(action) = action.clone() {
			run(&ctx, action, busy, error);
		}
	});
	let reason = if busy.get() {
		Some(SAVING.into())
	} else {
		reason
	};
	// An open account's only edit is its name, so Rename waits for one.
	let renaming = account.is_none_or(|account| current.name != account.name);
	let fit = account.is_some();
	let primary = renaming.then(|| {
			calm::primary_with_reason(
				SketchPrimary(if account.is_some() {
					"Rename account"
				} else {
					"Save"
				})
				.enabled(reason.is_none() && ready)
				.on_press({
					let save = save.clone();
					move || save()
				}),
				reason,
			)
		});
	// A new account's form is taller than a phone, so its Save stays pinned
	// at the foot of the sheet; a rename is short and keeps it in place.
	let (inline, pinned) = if fit { (primary, None) } else { (None, primary) };
	form = form
		.children(inline)
		.children((!error.get().is_empty()).then(|| Text(error.get()).role(Role::Alert)))
		.children(closing)
		.on_key(move |key| {
			if key.key == "Enter" && (key.meta || key.ctrl) {
				save();
				EventOutcome::Handled
			} else {
				EventOutcome::Unhandled
			}
		});
	ledger_layout::sheet(
		heading,
		"register-account-sheet",
		if fit {
			ledger_layout::Form::Fit
		} else {
			ledger_layout::Form::Full
		},
		match pinned {
			Some(pinned) => ledger_layout::Parts::titled(form).footer(pinned),
			None => ledger_layout::Parts::titled(form),
		},
		move || {
			if !busy.get_untracked() {
				close.close_sheet();
			}
		},
	)
}
