//! Account settings and opening balances.

use leptoskit::native::EventOutcome;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::AccountBalanceSource;
use openbudget_debt::Product;
use openbudget_serverpod_client::AccountTerms;
use openbudget_serverpod_client::AccountTermsInput;
use openbudget_serverpod_client::Terms;
use reactive_graph::traits::UpdateUntracked;
use openbudget_serverpod_client::CreateAccount;
use openbudget_serverpod_client::UpdateAccount;

use super::papers::Original;
use super::Context;
use super::debt;
use super::debt::TermsDraft;
use super::terms::AccountHandOver;
use super::entry::field;
use super::entry::labeled;
use super::table;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::routes::Accounts;
use crate::services::tasks;

/// Why the account's controls wait while it saves.
const SAVING: &str = "Saving the account…";
/// Why an account with money in it cannot close.
const CLOSE_AT_ZERO: &str = "Bring this account’s balance to zero before closing it.";

#[derive(Clone)]
struct Draft {
	name: String,
	currency: String,
	product: Product,
	balance: String,
	day: String,
}

#[derive(Clone)]
enum Save {
	Create {
		draft: Draft,
		balance: i64,
		date: String,
		terms: Option<Box<AccountTermsInput>>,
		/// The file the details were read from, kept once the account is.
		original: Option<Box<Original>>,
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
	Name {
		id: String,
		name: String,
	},
	Closed {
		id: String,
		was_closed: bool,
	},
	/// The account's product and terms before a change, or none.
	Terms {
		id: String,
		previous: Option<Box<(openbudget_debt::Product, openbudget_serverpod_client::Terms)>>,
	},
}

pub(super) async fn restore(
	ctx: &Context,
	restore: Restore,
) -> Result<(), crate::services::session::SessionError> {
	if let Restore::Terms { id, previous } = restore {
		return super::terms::restore(ctx, id, previous.map(|previous| *previous)).await;
	}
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
					Restore::Terms { .. } => unreachable!("terms are restored above"),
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
							terms,
							..
						} => {
							client
								.create_account(
									&token,
									&CreateAccount {
										entity_id: &entity,
										name: draft.name.trim(),
										kind: debt::account_kind(draft.product),
										currency_code: &draft.currency,
										balance_source: Some(AccountBalanceSource::Transactions),
										on_budget: Some(debt::on_budget(draft.product)),
										opening_balance_minor: Some(balance),
										opening_date: Some(&date),
										institution_id: None,
										note: None,
										terms: terms.map(|terms| *terms),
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
		let message = match &action {
			Save::Create {
				terms, original, ..
			} => {
				if let (Some(id), Some(terms)) = (&id, terms) {
					ctx.terms.put(
						id,
						Some(AccountTerms {
							id: None,
							account_id: id.clone(),
							product: terms.product,
							terms: terms.terms.clone(),
						}),
					);
				}
				ctx.accounts.add(account);
				match (&id, original) {
					(Some(id), Some(original)) => {
						if super::papers::keep(&ctx, id, original).await.is_ok() {
							format!("Added {name} and kept {} with it.", original.name)
						} else {
							format!(
								"Added {name}. Could not keep {}: attach it from the account.",
								original.name
							)
						}
					}
					_ => format!("Added {name}."),
				}
			}
			Save::Rename { .. } => {
				ctx.accounts.update(account);
				format!("Renamed the account to {name}.")
			}
			Save::Close { reopen, .. } => {
				ctx.accounts.update(account);
				format!("{} {name}.", if *reopen { "Reopened" } else { "Closed" })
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
	// The terms have their own remembered draft, so their fields update in
	// place as they are typed.
	let terms_draft = remember_keyed(&(&scope, "terms"), || {
		match ctx
			.memory
			.with_untracked(|state| state.account_hand_over.clone())
		{
			Some(AccountHandOver::SetUp {
				terms, currency, ..
			}) if account.is_none() => {
				TermsDraft::from_terms(&terms, currency.as_deref().unwrap_or(&default_currency))
			}
			_ => TermsDraft::default(),
		}
	});
	let original = remember_keyed(&(&scope, "original"), || {
		match ctx
			.memory
			.with_untracked(|state| state.account_hand_over.clone())
		{
			Some(AccountHandOver::SetUp { original, .. }) if account.is_none() => original,
			_ => None,
		}
	});
	let keep_original = remember_keyed(&(&scope, "keep"), || true);
	let draft = remember_keyed(&scope, || {
		let handed = account
			.is_none()
			.then(|| {
				ctx.memory
					.with_untracked(|state| state.account_hand_over.clone())
			})
			.flatten();
		match handed {
			Some(AccountHandOver::SetUp {
				name,
				product,
				balance,
				currency,
				..
			}) => {
				ctx.memory
					.update_untracked(|state| state.account_hand_over = None);
				let currency = currency.unwrap_or(default_currency);
				Draft {
					name,
					currency,
					product,
					balance,
					day: crate::services::initial_date(),
				}
			}
			_ => {
				Draft {
					name: account.map_or_else(String::new, |account| account.name.clone()),
					currency: default_currency,
					product: Product::Current,
					balance: String::new(),
					day: crate::services::initial_date(),
				}
			}
		}
	});
	let busy = remember_keyed(&scope, || false);
	let error = remember_keyed(&scope, String::new);
	let current = draft.get();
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
		.child(labeled(
			"Account name",
			field("Account name", &current.name)
				.unavailable(busy.get().then_some(SAVING))
				.on_change(move |value| draft.update(|draft| draft.name = value.to_owned())),
		));
	let action;
	let reason;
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
		reason = action.is_none().then(|| "Enter a new account name.".into());
		let reopen = account.closed_at.is_some();
		let label = if reopen {
			"Reopen account"
		} else {
			"Close account"
		};
		if let Some(id) = account.id.clone() {
			let flow = ctx.clone();
			let can_close = reopen || account.balance_minor == 0;
			form = form
				.child(
					calm::action(label)
						.unavailable(if busy.get() {
							Some(SAVING)
						} else {
							(!can_close).then_some(CLOSE_AT_ZERO)
						})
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
						}),
				)
				.children((!can_close).then(|| Text(CLOSE_AT_ZERO).class("text-sm")));
		}
	} else {
		let code = openbudget_money::normalize_currency_code(&current.currency);
		let owed = current.product.is_debt();
		let balance = if current.balance.trim().is_empty() {
			Some(0)
		} else {
			openbudget_money::parse_money_input(
				&current.balance,
				openbudget_money::currency_decimals_for_code(&code),
				!owed,
			)
		}
		// What a debt owes is typed as a positive amount and kept negative.
		.map(|balance| if owed { -balance } else { balance });
		let date = table::date(&current.day).map(table::wire_day);
		let terms = terms_draft.get().parse(current.product, &code);
		reason = if current.name.trim().is_empty() {
			Some("Enter an account name.".into())
		} else if openbudget_money::currency_for_code(&code).is_none() {
			Some("Enter a supported currency code.".into())
		} else if balance.is_none() {
			Some(if owed {
				"Enter what is owed now as an amount.".into()
			} else {
				"Enter a valid opening balance.".into()
			})
		} else if date.is_none() {
			Some("Enter an opening date in YYYY-MM-DD format.".into())
		} else {
			terms.as_ref().err().cloned()
		};
		let product = current.product;
		let terms = terms.ok().and_then(|terms| {
			let plain = Product::default_for(product.kind()) == product;
			(!plain || terms != Terms::default())
				.then(|| Box::new(AccountTermsInput::new(product, terms)))
		});
		action = if reason.is_none() {
			balance.zip(date).map(|(balance, date)| {
				Save::Create {
					draft: Draft {
						currency: code.clone(),
						..current.clone()
					},
					balance,
					date,
					terms,
					original: original
						.get()
						.filter(|_| keep_original.get())
						.map(Box::new),
				}
			})
		} else {
			None
		};
		form = form
			.child(super::terms::product_picker(
				current.product,
				busy.get(),
				move |product| draft.update(|draft| draft.product = product),
			))
			.child(labeled(
				"Currency code",
				field("Currency code", &current.currency)
					.unavailable(busy.get().then_some(SAVING))
					.on_change(move |value| {
						draft.update(|draft| draft.currency = value.to_owned())
					}),
			))
			.child(labeled(
				if owed { "Owed now" } else { "Opening balance" },
				field(
					if owed { "Owed now" } else { "Opening balance" },
					&current.balance,
				)
				.keyboard(calm_forms::amount_keyboard(&code))
				.unavailable(busy.get().then_some(SAVING))
				.on_change(move |value| draft.update(|draft| draft.balance = value.to_owned())),
			))
			.child(labeled(
				"Opening date",
				field("Opening date", &current.day)
					.unavailable(busy.get().then_some(SAVING))
					.on_change(move |value| draft.update(|draft| draft.day = value.to_owned())),
			))
			.children((!current.product.fields().is_empty()).then(|| {
				View()
					.class("gap-3")
					.child(calm::section_heading(if owed {
						"What was agreed"
					} else {
						"Rates and limits"
					}))
					.child(
						Text("Optional. Each figure sharpens what the account shows.")
							.class("text-sm"),
					)
					.child(super::terms::fields(
						current.product,
						&code,
						terms_draft,
						busy.get(),
					))
			}))
			.children(
				original
					.get()
					.map(|original| super::papers::keep_tick(&original, keep_original)),
			);
	}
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
	form = form
		.child(calm::primary_with_reason(
			SketchPrimary(if account.is_some() {
				"Rename account"
			} else {
				"Save"
			})
			.enabled(reason.is_none())
			.on_press({
				let save = save.clone();
				move || save()
			}),
			reason,
		))
		.children((!error.get().is_empty()).then(|| Text(error.get()).role(Role::Alert)))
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
		ledger_layout::Form::Full,
		ledger_layout::Parts::titled(form),
		move || {
			if !busy.get_untracked() {
				close.close_sheet();
			}
		},
	)
}

