//! Account settings and opening balances.

use crate::remember_keyed;
use leptoskit::native::EventOutcome;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::Account;
use openbudget_api::AccountBalanceSource;
use openbudget_api::AccountKind;
use openbudget_api::CreateAccount;
use openbudget_api::ServerException;
use openbudget_api::UpdateAccount;

use super::Context;
use super::table;
use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use crate::components::number_field;
use crate::components::sketch::NumberLook;
use openbudget_money::Sign;
use crate::components::balances::budget_amount;
use crate::components::budget_picker::worth::Read;
use crate::components::budget_picker::worth::read;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::routes::Accounts;
use crate::services::tasks;
use crate::theme::FIGURES;
use leptoskit_skribble::ink::tone_class;
use openbudget_messages::En;
use openbudget_messages::Messages;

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
	(
		AccountKind::Checking,
		"Current account",
		"Everyday money you spend from",
	),
	(AccountKind::Savings, "Savings", "Money set aside for later"),
	(AccountKind::Cash, "Cash", "Notes and coins in your pocket"),
	(
		AccountKind::CreditCard,
		"Credit card",
		"What you owe, paid off from your budget",
	),
];

#[derive(Clone)]
struct Draft {
	name: String,
	currency: String,
	kind: AccountKind,
	balance: String,
	day: String,
	on_budget: bool,
	value: bool,
	institution: Option<String>,
	note: Option<(String, String)>,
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
		note: Option<(String, String)>,
		name: String,
	},
	Close {
		id: String,
		reopen: bool,
	},
}

#[derive(Clone)]
pub(super) enum Restore {
	Name {
		id: String,
		name: String,
		note: Option<String>,
	},
	Closed {
		id: String,
		was_closed: bool,
	},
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
					Restore::Name { id, name, note } => {
						let mut input = UpdateAccount::new(&id);
						input.name = Some(&name);
						input.note = note.as_deref();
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
		Save::Rename { id, .. } | Save::Close { id, .. } => match ctx.accounts.state() {
			crate::services::budget_accounts::AccountsState::Ready(accounts) => accounts
				.into_iter()
				.find(|account| account.id.as_ref() == Some(id)),
			_ => None,
		},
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
										balance_source: Some(draft.source()),
										on_budget: Some(spending(draft.kind) && draft.on_budget),
										opening_balance_minor: Some(balance),
										opening_date: Some(&date),
										institution_id: draft.institution.as_deref(),
										note: None,
									},
								)
								.await
						}
						Save::Rename { id, name, note } => {
							let mut input = UpdateAccount::new(&id);
							input.name = Some(name.trim());
							input.note = note.as_ref().map(|(_, new)| new.trim());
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
		let Ok(details) = result else {
			let _ = busy.try_set(false);
			let _ = error
				.try_set("Could not save the account. Your changes are kept. Try again.".into());
			return;
		};
		let account = details.account;
		let name = account.name.clone();
		let id = account.id.clone();
		if let Save::Create {
			draft,
			balance,
			date,
		} = &action
		{
			let (date, balance) = (date.clone(), *balance);
			// Older account.create responses can lack the opening valuation.
			// Check before writing so an atomic create never gets a duplicate.
			if draft.source() == AccountBalanceSource::Valuations
				&& balance != 0
				&& let Some(id) = id.clone()
			{
				let _ = ctx
					.session
					.request_once(generation, |client, token| async move {
						if client.list_valuations(&token, &id).await?.is_empty() {
							client
								.set_valuation(&token, &id, &date, balance, None)
								.await?;
						}
						Ok(())
					})
					.await;
				if ctx.session.generation() != generation {
					return;
				}
			}
		}
		let _ = busy.try_set(false);
		let message = match action {
			Save::Create { .. } => {
				ctx.accounts.add(account);
				format!("Added {name}.")
			}
			Save::Rename { ref note, .. } => {
				ctx.accounts.update(account);
				if note.is_some() {
					En.tracking_saved().into()
				} else {
					format!("Renamed the account to {name}.")
				}
			}
			Save::Close { reopen, .. } => {
				ctx.accounts.update(account);
				format!("{} {name}.", if reopen { "Reopened" } else { "Closed" })
			}
		};
		let undo = previous.and_then(|previous| {
			let id = previous.id?;
			match &action {
				Save::Rename { note, .. } => {
					let message = if note.is_some() {
						En.tracking_restored().into()
					} else {
						format!("Restored the account name {}.", previous.name)
					};
					Some((
						Restore::Name {
							id,
							name: previous.name,
							note: note.as_ref().map(|(old, _)| old.clone()),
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
	let kind = kinds()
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
					Text(
						name.chars()
							.next()
							.unwrap_or('N')
							.to_uppercase()
							.to_string(),
					)
					.class(
						"size-8 shrink-0 rounded-[10px] border-2 text-center text-base font-bold leading-7",
					)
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
						.child(
							Text(kind.to_owned())
								.class("text-sm")
								.class(tone_class("text", on)),
						),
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
	if ctx
		.session
		.budget_entity(&ctx.route.entity_id)
		.is_some_and(|e| e.archived_at.is_some())
	{
		return super::no_account(ctx, En.tracking_settings(), En.tracking_archived());
	}
	let default_currency = ctx
		.session
		.budget_entity(&ctx.route.entity_id)
		.map_or_else(String::new, |entity| entity.base_currency_code);
	let scope = (
		ctx.session.generation(),
		&ctx.route.entity_id,
		account.and_then(|account| account.id.as_deref()),
	);
	let draft = remember_keyed(&scope, || Draft {
		name: account.map_or_else(String::new, |account| account.name.clone()),
		currency: default_currency,
		kind: AccountKind::Checking,
		balance: String::new(),
		day: super::valuation::today(ctx)
			.map(|day| day.to_string())
			.unwrap_or_default(),
		on_budget: true,
		value: false,
		institution: None,
		note: None,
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
		.children((!error.get().is_empty()).then(|| Text(error.get()).role(Role::Alert)))
		// A bank link first, in one card; adding by hand follows it.
		.children(account.is_none().then(|| {
			crate::components::sketch::long_sticker(
				crate::theme::SKY,
				62,
				View()
					.class("w-full gap-1 px-3 py-3")
					.child(
						View()
							.class("flex-row items-center gap-2")
							.child(Icon::Accounts.draw("size-5 shrink-0", crate::theme::SKY.pen))
							.child(
								Text("Connect a bank")
									.role(Role::Heading)
									.class("text-base font-bold"),
							),
					)
					.child(
						Text("Transactions arrive on their own, ready to categorise.")
							.class("text-sm")
							.class(crate::theme::TEXT_INK_2),
					)
					.child(super::bank::entry(ctx).class("self-start")),
			)
		}))
		.children(account.is_none().then(|| calm::section_heading("Or add it by hand")))
		.children(account.is_none().then(|| banks(ctx, draft)))
		.child(labeled(
			"Account name",
			field("Account name", &current.name)
				.unavailable(busy.get().then_some(SAVING))
				.on_change(move |value| draft.update(|draft| draft.name = value.to_owned())),
		));
	let action;
	let reason;
	let mut closing = None;
	let mut delete = None;
	if let Some(account) = account {
		action = account
			.id
			.clone()
			.filter(|_| {
				!current.name.trim().is_empty()
					&& (current.name != account.name || current.note_change().is_some())
			})
			.map(|id| Save::Rename {
				id,
				name: current.name.clone(),
				note: current.note_change(),
			});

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
			let by_value = account.balance_source == "valuations";
			let kind = kind_name(&account.kind);
			delete = Some(deletion(ctx, account, &id, busy, error));
			let notes = notes(ctx, &id, draft);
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
			let money = budget_amount(
				account.balance_minor.saturating_abs(),
				&account.currency_code,
			);
			let control = if can_close {
				if reopen { calm::action(label) } else { calm::danger_action(label) }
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
			} else if by_value {
				let target =
					crate::routes::Accounts::for_account(&ctx.route.entity_id, account.id.clone());
				calm::action(En.tracking_history())
					.unavailable(busy.get().then_some(SAVING))
					.on_press(move || moving.navigation.navigate(target.clone()))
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
						} else if by_value {
							En.tracking_close_value().to_owned()
						} else {
							// Why an account with money in it cannot close yet.
							if account.balance_minor < 0 {
								format!(
									"To close {}, pay off the {money} it owes first.",
									account.name
								)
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
					.children(delete.take().map(|delete| {
						View()
							.class("gap-2")
							.child(calm::rule(calm::Rule::Light))
							.child(delete)
					})),
			);
			// The balance first, then how to change it, then the notes.
			form = form
				.child(facts)
				.child(Text(En.tracking_adjustment()).class("text-sm"))
				.child(notes);
		}
	} else {
		let code = openbudget_money::normalize_currency_code(&current.currency);
		let balance = if current.balance.trim().is_empty() {
			Some(0)
		} else {
			number_field::amount(
				&current.balance,
				openbudget_money::currency_decimals_for_code(&code),
				true,
			)
		};
		let balance = balance
			.filter(|v| v.unsigned_abs() <= openbudget_money::MAX_SAFE_MINOR as u64)
			.map(|v| signed_balance(current.kind, v));
		let today = super::valuation::today(ctx);
		let date = table::date(&current.day)
			.filter(|day| {
				*day >= chrono::NaiveDate::from_ymd_opt(1900, 1, 1).unwrap()
					&& today.is_some_and(|today| {
						*day <= if current.source() == AccountBalanceSource::Valuations {
							today
						} else {
							today + chrono::Days::new(1)
						}
					})
			})
			.map(table::wire_day);
		reason = if current.name.trim().is_empty() {
			Some("Name the account to save it.".into())
		} else if openbudget_money::currency_for_code(&code).is_none() {
			Some("Enter a supported currency code.".into())
		} else if balance.is_none() {
			Some("Enter a valid opening balance.".into())
		} else if date.is_none() {
			Some(En.tracking_date_invalid().into())
		} else {
			None
		};
		action = if reason.is_none() {
			balance
				.zip(date.clone())
				.map(|(balance, date)| Save::Create {
					draft: Draft {
						currency: code.clone(),
						..current.clone()
					},
					balance,
					date,
				})
		} else {
			None
		};
		let expanded = remember_keyed(&scope, || false);
		let selected = kinds()
			.into_iter()
			.find(|(kind, ..)| *kind == current.kind)
			.unwrap()
			.1;

		// The everyday types as picture tiles, always in view; loans,
		// property and the rest behind one more tap.
		let tiles = KINDS.map(|(kind, name, _)| {
			let (icon, hue) = match kind {
				AccountKind::Checking => (Icon::Accounts, crate::theme::LIME),
				AccountKind::Savings => (Icon::PiggyBank, crate::theme::MINT),
				AccountKind::Cash => (Icon::Banknote, crate::theme::SUN),
				_ => (Icon::Card, crate::theme::SKY),
			};
			calm_forms::choice_tile(name, icon, hue, current.kind == kind).on_press(move || {
				draft.update(|draft| draft.choose(kind));
				expanded.set(false);
			})
		});
		let others = !spending(current.kind);
		form = form
			.child(crate::components::planning::labelled_tiles("Account type", tiles.into()))
			// A type from the longer list, named while the list is folded.
			.children((others && !expanded.get()).then(|| {
				Text(selected).class("text-base font-semibold")
			}))
			.children((!new_for_spending).then(|| {
				calm::action(if expanded.get() {
					En.tracking_hide_kinds()
				} else {
					En.tracking_choose()
				})
				.on_press(move || expanded.update(|v| *v = !*v))
			}))
			.children(expanded.get().then(|| {
				calm_forms::choice_group(
					En.tracking_choose(),
					kinds()
						.into_iter()
						.filter(|(kind, ..)| !spending(*kind))
						.map(|(kind, name, detail)| {
							calm_forms::choice_detail(name, detail, current.kind == kind).on_press(
								move || {
									draft.update(|draft| draft.choose(kind));
									expanded.set(false);
								},
							)
						}),
				)
			}))
			.children((!new_for_spending).then(|| tracking(draft)))
			.child(labeled(
				"Currency code",
				field("Currency code", &current.currency)
					.unavailable(busy.get().then_some(SAVING))
					.on_change(move |value| {
						draft.update(|draft| draft.currency = value.to_owned())
					}),
			))
			.child(
				NumberField::of(
					&"opening-balance",
					Kind::money(&code, Sign::Signed),
					&current.balance,
					move |text| draft.update(|draft| draft.balance = text),
				)
				.field(
					"Opening balance",
					NumberLook::plain(29),
					&current.balance,
					&format!(
						"{}0.00",
						openbudget_money::currency_for_code(&code)
							.map(|currency| currency.symbol.to_string())
							.unwrap_or_default()
					),
					busy.get().then_some(SAVING),
					None,
				),
			)
			.child(calm_forms::required_date_picker(
				calendar,
				"Opening date",
				table::date(&current.day),
			))
			.child(preview(&current, &code, balance))
			.children(
				balance
					.zip(date)
					.and_then(|(minor, date)| super::valuation::preview(ctx, &code, minor, date)),
			);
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

	let renaming = account
		.is_none_or(|account| current.name != account.name || current.note_change().is_some());
	let fit = account.is_some();
	let primary = renaming.then(|| {
		calm::primary_with_reason(
			SketchPrimary(if current.note_change().is_some() {
				En.tracking_save()
			} else if account.is_some() {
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
	let (inline, pinned) = if fit {
		(primary, None)
	} else {
		(None, primary)
	};
	form = form
		.children(inline)
		.children(closing)
		.children(delete)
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

fn kinds() -> [(AccountKind, &'static str, &'static str); 11] {
	use AccountKind::*;
	[
		KINDS[0],
		KINDS[1],
		KINDS[2],
		KINDS[3],
		(Loan, En.tracking_loan(), En.tracking_loan_hint()),
		(
			Mortgage,
			En.tracking_mortgage(),
			En.tracking_mortgage_hint(),
		),
		(
			Investment,
			En.tracking_investment(),
			En.tracking_investment_hint(),
		),
		(
			Property,
			En.tracking_property(),
			En.tracking_property_hint(),
		),
		(Vehicle, En.tracking_vehicle(), En.tracking_vehicle_hint()),
		(OtherAsset, En.tracking_asset(), En.tracking_asset_hint()),
		(OtherLiability, En.tracking_debt(), En.tracking_debt_hint()),
	]
}

pub(super) fn kind_name(kind: &str) -> &'static str {
	match kind {
		"otherLiability" => En.tracking_debt(),
		"otherAsset" => En.tracking_asset(),
		"vehicle" => En.tracking_vehicle(),
		"property" => En.tracking_property(),
		_ => calm::account_kind_name(kind),
	}
}

fn spending(kind: AccountKind) -> bool {
	KINDS.iter().any(|(value, ..)| *value == kind)
}

fn debt(kind: AccountKind) -> bool {
	matches!(
		kind,
		AccountKind::Loan
			| AccountKind::Mortgage
			| AccountKind::CreditCard
			| AccountKind::OtherLiability
	)
}

fn signed_balance(kind: AccountKind, amount: i64) -> i64 {
	if debt(kind) {
		-amount.saturating_abs()
	} else {
		amount
	}
}

impl Draft {
	fn source(&self) -> AccountBalanceSource {
		if spending(self.kind) {
			AccountBalanceSource::Transactions
		} else if self.value || matches!(self.kind, AccountKind::Property | AccountKind::Vehicle) {
			AccountBalanceSource::Valuations
		} else {
			AccountBalanceSource::Transactions
		}
	}

	fn choose(&mut self, kind: AccountKind) {
		self.kind = kind;
		self.value = matches!(
			kind,
			AccountKind::Investment
				| AccountKind::OtherAsset
				| AccountKind::Property
				| AccountKind::Vehicle
		);
	}

	fn note_change(&self) -> Option<(String, String)> {
		self.note.clone().filter(|(old, new)| old != new.trim())
	}
}

fn tracking(draft: RwSignal<Draft>) -> Element {
	let current = draft.get();
	let mut section = View().class("gap-1");
	if spending(current.kind) {
		section = section.child(calm_forms::choice_group(
			En.tracking_plan(),
			[true, false].map(|on| {
				calm_forms::choice(
					if on {
						En.tracking_on()
					} else {
						En.tracking_off()
					},
					on == current.on_budget,
				)
				.on_press(move || draft.update(|d| d.on_budget = on))
			}),
		));
	} else {
		section = section.child(Text(En.tracking_off()));
		if matches!(current.kind, AccountKind::Property | AccountKind::Vehicle) {
			section = section.child(Text(En.tracking_value()));
		} else {
			section = section.child(calm_forms::choice_group(
				En.tracking_source(),
				[true, false].map(|value| {
					calm_forms::choice(
						if value {
							En.tracking_value()
						} else {
							En.tracking_transactions()
						},
						value == current.value,
					)
					.on_press(move || draft.update(|d| d.value = value))
				}),
			));
		}
	}
	section.children(debt(current.kind).then(|| Text(En.tracking_debt_sign())))
}

fn banks(ctx: &Context, draft: RwSignal<Draft>) -> Element {
	let key = (ctx.session.generation(), &ctx.route.entity_id);
	let open = remember_keyed(&key, || false);
	let query = remember_keyed(&key, String::new);
	let mut form = View().class("gap-1").child(
		calm::action(if open.get() {
			En.tracking_hide()
		} else {
			En.tracking_bank()
		})
		.on_press(move || open.update(|v| *v = !*v)),
	);
	if !open.get() {
		return form.children(
			draft
				.get()
				.institution
				.is_some()
				.then(|| Text(En.tracking_bank_hint())),
		);
	}
	let country = ctx
		.session
		.budget_entity(&ctx.route.entity_id)
		.map(|e| e.country_code)
		.unwrap_or_default();
	let text = query.get();
	form = form.child(labeled(
		En.tracking_search(),
		field(En.tracking_search(), &text).on_change(move |s| query.set(s.to_owned())),
	));
	let (state, retry) = read(
		("institutions", country.clone(), text.clone()),
		&ctx.session,
		async move |client, token| client.institutions(&token, &country, &text).await,
	);
	match state {
		Read::Loading => form.child(Text(En.tracking_bank_busy())),
		Read::Failed => form.child(calm::error_retry(En.tracking_bank_error(), move || {
			retry.update(|n| *n += 1)
		})),
		Read::Ready(rows) if rows.is_empty() => form.child(Text(En.tracking_none())),
		Read::Ready(rows) => {
			let popular = query.get().trim().is_empty();
			form.child(Text(if popular {
				En.tracking_popular()
			} else {
				En.tracking_results()
			}))
			.children(
				rows.into_iter()
					.take(if popular { 6 } else { usize::MAX })
					.map(|row| {
						calm::action(row.name.clone()).on_press(move || {
							draft.update(|d| {
								d.name = row.name.clone();
								d.institution = Some(row.id.clone());
							});
							open.set(false);
						})
					}),
			)
		}
	}
}

fn notes(ctx: &Context, id: &str, draft: RwSignal<Draft>) -> Element {
	let open = remember_keyed(&(ctx.session.generation(), id), || false);
	if !open.get() {
		return calm::action(En.tracking_edit()).on_press(move || open.set(true));
	}
	let account = id.to_owned();
	let (state, retry) = read(("notes", id), &ctx.session, async move |client, token| {
		client.account_note(&token, &account).await
	});
	match state {
		Read::Loading => Text(En.tracking_notes_busy()),
		Read::Failed => {
			calm::error_retry(En.tracking_notes_error(), move || retry.update(|n| *n += 1))
		}
		Read::Ready(row) => {
			let original = row.note.unwrap_or_default();
			let text = draft
				.get()
				.note
				.map(|(_, text)| text)
				.unwrap_or_else(|| original.clone());
			labeled(
				En.tracking_notes(),
				field(En.tracking_notes(), &text).on_change(move |text| {
					draft.update(|d| d.note = Some((original.clone(), text.to_owned())))
				}),
			)
		}
	}
}

fn deletion(
	ctx: &Context,
	account: &Account,
	id: &str,
	busy: RwSignal<bool>,
	error: RwSignal<String>,
) -> Element {
	let confirm = remember_keyed(&(ctx.session.generation(), id), || false);
	if !confirm.get() {
		return calm::danger_action(En.tracking_delete())
			.unavailable(busy.get().then_some(SAVING))
			.on_press(move || confirm.set(true));
	}
	let mut panel = View()
		.class("gap-2")
		.child(Text(account.name.clone()).class("text-base font-bold"))
		.child(
			calm::action(En.tracking_keep())
				.unavailable(busy.get().then_some(SAVING))
				.on_press(move || confirm.set(false)),
		);
	let ctx = ctx.clone();
	let id = id.to_owned();
	panel = panel.child(Text(En.tracking_warning()));
	panel.child(
		calm::danger_action(En.tracking_confirm())
			.unavailable(busy.get().then_some(SAVING))
			.on_press(move || {
				if busy.get_untracked() {
					return;
				}
				busy.set(true);
				let (ctx, id) = (ctx.clone(), id.clone());
				tasks::spawn(async move {
					let generation = ctx.session.generation();
					// The server takes both sides of each transfer, and refuses
					// an account the books or a locked month still need.
					let result = ctx
						.session
						.request_once(generation, |client, token| async move {
							client.delete_account(&token, &id).await
						})
						.await;
					if ctx.session.generation() != generation {
						return;
					}
					let _ = busy.try_set(false);
					if let Err(problem) = result {
						let refused =
							crate::components::tax::exception(&problem) == Some(ServerException::Validation);
						let _ = error.try_set(
							if refused {
								En.tracking_refused()
							} else {
								En.tracking_delete_error()
							}
							.into(),
						);
						return;
					}
					ctx.accounts
						.load(&ctx.session, &ctx.navigation, &ctx.route.entity_id);
					ctx.memory
						.update(|state| state.announce(En.tracking_deleted().into()));
					if ctx.navigation.current() == ctx.route.clone().into() {
						ctx.navigation.replace(Accounts::new(&ctx.route.entity_id));
					}
				});
			}),
	)
}

pub(super) fn closed(ctx: &Context, accounts: &[Account]) -> Element {
	let key = (ctx.session.generation(), &ctx.route.entity_id);
	let open = remember_keyed(&key, || false);
	let mut panel = View().class("gap-1").child(
		calm::action(if open.get() {
			En.tracking_hide_closed()
		} else {
			En.tracking_closed()
		})
		.on_press(move || open.update(|v| *v = !*v)),
	);
	if !open.get() {
		return panel;
	}
	let entity = ctx.route.entity_id.clone();
	let ids: Vec<_> = accounts.iter().map(|a| (&a.id, &a.closed_at)).collect();
	let (state, retry) = read(
		("closed", entity.clone(), ids),
		&ctx.session,
		async move |client, token| client.closed_accounts(&token, &entity).await,
	);
	match state {
		Read::Loading => panel.child(Text(En.tracking_closed_busy())),
		Read::Failed => panel.child(calm::error_retry(En.tracking_closed_error(), move || {
			retry.update(|n| *n += 1)
		})),
		Read::Ready(rows) => {
			if rows.is_empty() {
				panel = panel.child(Text(En.tracking_no_closed()))
			}
			panel.children(rows.into_iter().filter_map(|row| {
				let id = row.id.clone()?;
				let ctx = ctx.clone();
				let route = ctx.route.clone().with_sheet(&format!("account:{id}"));
				Some(calm::action(row.name.clone()).on_press(move || {
					if let crate::services::budget_accounts::AccountsState::Ready(accounts) =
						ctx.accounts.state()
						&& !accounts.iter().any(|a| a.id == row.id)
					{
						ctx.accounts.add(row.clone());
					}
					ctx.navigation.navigate(route.clone());
				}))
			}))
		}
	}
}
