//! Wallet settings: the wallet's name, and for an address that lives on
//! several EVM networks, which of them OpenBudget reads.
//!
//! Dropping a network that holds value asks first, in the sheet, and says
//! what leaves net worth, one amount per currency. "Look for assets on
//! other networks" previews the same address on the networks the wallet
//! doesn't read and ticks the ones that hold something. The address only
//! goes to the server; nothing here can move money.

use leptoskit::prelude::*;
use leptoskit_skribble::skribble_core::InkShape;
use openbudget_api::Account;
use openbudget_api::ServerException;
use openbudget_api::SyncStatus;
use openbudget_api::UpdateAccount;
use openbudget_api::Wallet;
use openbudget_api::WalletHolding;
use openbudget_api::WalletNetwork;
use openbudget_api::WalletPreview;
use openbudget_api::WalletPreviewNetwork;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::Context;
use super::networks;
use crate::components::balances::named_amount;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::intake::Failure;
use crate::components::intake::failure;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::focus_drawn;
use crate::remember_keyed;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::theme::*;

/// The sheet that holds the wallet's settings.
pub(in crate::components::account_register) const SHEET: &str = "wallet-settings";

/// Something the sheet just did, in words.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Note {
	pub(super) message: String,
	pub(super) good: bool,
}

impl Note {
	fn good(message: String) -> Self {
		Self {
			message,
			good: true,
		}
	}

	fn bad(message: String) -> Self {
		Self {
			message,
			good: false,
		}
	}
}

/// Where "Look for assets on other networks" stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Look {
	#[default]
	Idle,
	Loading,
	Loaded(WalletPreview),
	Failed {
		rate_limited: bool,
	},
}

#[derive(Clone, Copy)]
pub(super) struct State {
	name: RwSignal<Option<String>>,
	name_busy: RwSignal<bool>,
	name_note: RwSignal<Option<Note>>,
	/// The networks ticked, when they differ from what the wallet reads.
	draft: RwSignal<Option<Vec<WalletNetwork>>>,
	confirming: RwSignal<bool>,
	saving: RwSignal<bool>,
	networks_note: RwSignal<Option<Note>>,
	look: RwSignal<Look>,
	/// What this server can read; `None` until known, or when it can't be
	/// had (then nothing is said to be missing).
	supported: RwSignal<Option<Vec<WalletNetwork>>>,
}

fn state(session: &Session, wallet_id: &str) -> State {
	let key = (session.generation(), wallet_id, "wallet-settings");
	State {
		name: remember_keyed(&(key, "name"), || None::<String>),
		name_busy: remember_keyed(&(key, "name-busy"), || false),
		name_note: remember_keyed(&(key, "name-note"), || None::<Note>),
		draft: remember_keyed(&(key, "draft"), || None::<Vec<WalletNetwork>>),
		confirming: remember_keyed(&(key, "confirming"), || false),
		saving: remember_keyed(&(key, "saving"), || false),
		networks_note: remember_keyed(&(key, "networks-note"), || None::<Note>),
		look: remember_keyed(&(key, "look"), Look::default),
		supported: remember_keyed(&(key, "supported"), || None::<Vec<WalletNetwork>>),
	}
}

/// The EVM networks the sheet offers, in catalogue order: those the wallet
/// reads, those ticked, and those this server can read.
pub(super) fn offered(
	wallet: &Wallet,
	draft: &[WalletNetwork],
	supported: Option<&[WalletNetwork]>,
) -> Vec<WalletNetwork> {
	let reading = networks::reading(wallet);
	networks::ALL
		.into_iter()
		.filter(|network| networks::is_evm(*network))
		.filter(|network| {
			reading.contains(network)
				|| draft.contains(network)
				|| supported.is_none_or(|supported| supported.contains(network))
		})
		.collect()
}

/// The networks that would be read after saving: the home network always,
/// and every other one ticked, in catalogue order.
pub(super) fn picked(
	wallet: &Wallet,
	draft: &[WalletNetwork],
	supported: Option<&[WalletNetwork]>,
) -> Vec<WalletNetwork> {
	offered(wallet, draft, supported)
		.into_iter()
		.filter(|network| *network == wallet.network || draft.contains(network))
		.collect()
}

fn same_set(a: &[WalletNetwork], b: &[WalletNetwork]) -> bool {
	a.len() == b.len() && a.iter().all(|network| b.contains(network))
}

/// The networks the wallet reads now that saving would drop and that hold
/// value, and what that value is per currency.
pub(super) fn leaving(
	wallet: &Wallet,
	holdings: &[WalletHolding],
	picked: &[WalletNetwork],
) -> (Vec<WalletNetwork>, Vec<(String, i64)>) {
	let mut dropped = Vec::new();
	let mut sums: Vec<(String, i64)> = Vec::new();
	for network in networks::reading(wallet) {
		if picked.contains(&network) {
			continue;
		}
		let subtotal: Vec<(String, i64)> = networks::subtotals(holdings, network)
			.into_iter()
			.filter(|(_, minor)| *minor > 0)
			.collect();
		if subtotal.is_empty() {
			continue;
		}
		dropped.push(network);
		for (code, minor) in subtotal {
			match sums.iter_mut().find(|(seen, _)| *seen == code) {
				Some((_, sum)) => *sum = sum.saturating_add(minor),
				None => sums.push((code, minor)),
			}
		}
	}
	(dropped, sums)
}

/// The networks a preview found something on that the wallet doesn't read
/// and this server can.
pub(super) fn found(
	preview: &WalletPreview,
	reading: &[WalletNetwork],
	supported: Option<&[WalletNetwork]>,
) -> Vec<WalletNetwork> {
	preview
		.networks
		.iter()
		.filter(|row| {
			networks::is_evm(row.network)
				&& !reading.contains(&row.network)
				&& supported.is_none_or(|supported| supported.contains(&row.network))
				&& row.read_error.is_none()
				&& row.holding_count > 0
		})
		.map(|row| row.network)
		.collect()
}

/// How many networks the wallet doesn't read a preview looked at.
pub(super) fn checked(
	preview: &WalletPreview,
	reading: &[WalletNetwork],
	supported: Option<&[WalletNetwork]>,
) -> i64 {
	let count = preview
		.networks
		.iter()
		.filter(|row| {
			!reading.contains(&row.network)
				&& supported.is_none_or(|supported| supported.contains(&row.network))
		})
		.count();
	i64::try_from(count).unwrap_or(i64::MAX)
}

/// What a preview row says a network holds.
fn preview_value(row: &WalletPreviewNetwork) -> String {
	if row.read_error.is_some() {
		return En.wallet_settings_network_not_read().to_owned();
	}
	match (row.value_minor, row.value_currency_code.as_deref()) {
		(Some(minor), Some(code)) => named_amount(minor, code),
		_ if row.holding_count > 0 => En.crypto_breakdown_chain_holdings(row.holding_count),
		_ => En.wallet_settings_network_nothing().to_owned(),
	}
}

/// What each offered network holds, as far as the sheet knows.
fn value(
	network: WalletNetwork,
	wallet: &Wallet,
	holdings: &[WalletHolding],
	look: &Look,
) -> String {
	if networks::reading(wallet).contains(&network) {
		return networks::amounts(&networks::subtotals(holdings, network))
			.unwrap_or_else(|| En.wallet_settings_network_nothing().to_owned());
	}
	if let Look::Loaded(preview) = look
		&& let Some(row) = preview.networks.iter().find(|row| row.network == network)
	{
		return preview_value(row);
	}
	En.wallet_settings_network_not_read().to_owned()
}

/// Opens the settings sheet, reading which networks this server can read.
pub(super) fn open(ctx: &Context, wallet: &Wallet, focus: leptoskit::native::FocusRequest) {
	let Some(wallet_id) = wallet.id.clone() else {
		return;
	};
	let state = state(&ctx.session, &wallet_id);
	state.name.set(None);
	state.name_note.set(None);
	state.draft.set(None);
	state.confirming.set(false);
	state.networks_note.set(None);
	state.look.set(Look::Idle);
	let session = ctx.session.clone();
	tasks::spawn(async move {
		let supported = session
			.request(|client, token| async move { client.wallet_supported_networks(&token).await })
			.await;
		// Without the list, the sheet offers every network and lets the
		// server answer for each.
		if let Ok(supported) = supported
			&& state.supported.try_get_untracked().is_some()
		{
			state.supported.set(Some(supported));
		}
	});
	ctx.open_sheet(ctx.route.clone().with_sheet(SHEET), focus);
}

pub(super) fn sheet(
	ctx: &Context,
	account: &Account,
	wallet: &Wallet,
	holdings: &[WalletHolding],
	page: super::State,
) -> Element {
	let Some(wallet_id) = wallet.id.clone() else {
		return View();
	};
	let state = state(&ctx.session, &wallet_id);
	let busy = state.saving.get() || state.name_busy.get();
	let close = ctx.clone();
	let body = View()
		.class("gap-5")
		.child(
			View()
				.class("flex-row items-center justify-between gap-2")
				.child(
					Heading(2, En.wallet_settings_title().to_owned())
						.class(DISPLAY)
						.class("min-w-0 flex-1 text-xl"),
				)
				.child(focus_drawn(
					ledger_layout::icon_button(&En.wallet_settings_close().to_owned(), Icon::Close)
						.class("relative")
						.unavailable(busy.then(|| En.wallet_settings_name_saving().to_owned()))
						.on_press(move || close.close_sheet()),
					InkShape::Ellipse,
					210,
					"wallet-settings-close",
				)),
		)
		.child(name_section(ctx, account, page, state))
		.child(calm::rule(calm::Rule::Light))
		.child(if networks::is_evm(wallet.network) {
			networks_section(ctx, account, wallet, holdings, page, state)
		} else {
			single_network(wallet.network)
		});
	let closing = ctx.clone();
	ledger_layout::sheet(
		&En.wallet_settings_title().to_owned(),
		"wallet-settings-sheet",
		ledger_layout::Form::Full,
		ledger_layout::Parts::titled(body),
		move || closing.close_sheet(),
	)
}

fn note_view(note: Note) -> Element {
	if note.good {
		Status(note.message).class("text-base")
	} else {
		Alert(note.message)
			.class("text-base")
			.class(TEXT_OVERSPENT_PEN)
	}
}

/// Why Save name can't be pressed, when it can't.
pub(super) fn name_reason(typed: &str, current: &str, busy: bool) -> Option<String> {
	if busy {
		return Some(En.wallet_settings_name_saving().to_owned());
	}
	let typed = typed.trim();
	if typed.is_empty() {
		return Some(En.wallet_settings_name_blank().to_owned());
	}
	(typed == current).then(|| En.wallet_settings_name_same().to_owned())
}

fn name_section(ctx: &Context, account: &Account, page: super::State, state: State) -> Element {
	let typed = state.name.get().unwrap_or_else(|| account.name.clone());
	let busy = state.name_busy.get();
	let reason = name_reason(&typed, &account.name, busy);
	let save = {
		let (ctx, account) = (ctx.clone(), account.clone());
		move || rename(&ctx, &account, page, state)
	};
	let input = TextInput()
		.aria_label(En.wallet_settings_name_label().to_owned())
		.value(typed)
		.test_id("wallet-settings-name")
		.enabled(!busy)
		.on_change(move |value| {
			state.name.set(Some(value.to_owned()));
			state.name_note.set(None);
		});
	let input = crate::components::calm_forms::submits(input, save.clone());
	View()
		.class("gap-2")
		.child(
			Text(En.wallet_settings_name_label().to_owned())
				.aria_hidden(true)
				.class("text-sm font-semibold"),
		)
		.child(crate::components::sketch::sketch_input(input))
		.child(
			calm::action(En.wallet_settings_name_save().to_owned())
				.test_id("wallet-settings-name-save")
				.class("self-start")
				.unavailable(reason)
				.on_press(save),
		)
		.children(state.name_note.get().map(note_view))
}

fn rename(ctx: &Context, account: &Account, page: super::State, state: State) {
	let typed = state
		.name
		.get_untracked()
		.unwrap_or_else(|| account.name.clone());
	if name_reason(&typed, &account.name, state.name_busy.get_untracked()).is_some() {
		return;
	}
	let Some(account_id) = account.id.clone() else {
		return;
	};
	let name = typed.trim().to_owned();
	state.name_busy.set(true);
	state.name_note.set(None);
	let session = ctx.session.clone();
	let accounts = ctx.accounts;
	let entity_id = ctx.route.entity_id.clone();
	let _ = page;
	tasks::spawn(async move {
		let result = session
			.request(|client, token| {
				let (account_id, name) = (account_id.clone(), name.clone());
				async move {
					client
						.update_account(
							&token,
							&UpdateAccount {
								account_id: &account_id,
								name: Some(&name),
								kind: None,
								on_budget: None,
								institution_id: None,
								clear_institution: None,
								note: None,
								sort_order: None,
							},
						)
						.await
				}
			})
			.await;
		if state.name_busy.try_get_untracked().is_none() {
			return;
		}
		state.name_busy.set(false);
		match result {
			Ok(_) => {
				accounts.refresh(&session, &entity_id);
				state.name.set(None);
				state
					.name_note
					.set(Some(Note::good(En.wallet_settings_name_saved().to_owned())));
			}
			Err(error) => {
				if let Some(failure) = failure(&error) {
					state.name_note.set(Some(Note::bad(match failure {
						Failure::Offline => En.wallet_settings_name_offline().to_owned(),
						_ => En.wallet_settings_name_failed().to_owned(),
					})));
				}
			}
		}
	});
}

fn single_network(network: WalletNetwork) -> Element {
	View()
		.test_id("wallet-settings-single")
		.class("gap-2")
		.child(calm::section_heading(
			&En.wallet_settings_networks_title().to_owned(),
		))
		.child(
			Text(En.wallet_settings_single_network(networks::label(network)))
				.class("text-base")
				.class(TEXT_INK_2),
		)
}

fn networks_section(
	ctx: &Context,
	account: &Account,
	wallet: &Wallet,
	holdings: &[WalletHolding],
	page: super::State,
	state: State,
) -> Element {
	let reading = networks::reading(wallet);
	let supported = state.supported.get();
	let supported = supported.as_deref();
	let draft = state.draft.get().unwrap_or_else(|| reading.clone());
	let look = state.look.get();
	let saving = state.saving.get();
	let offered = offered(wallet, &draft, supported);
	let picked = picked(wallet, &draft, supported);
	let changed = !same_set(&picked, &reading);
	let (dropping, sums) = leaving(wallet, holdings, &picked);
	let confirming = state.confirming.get() && !dropping.is_empty();

	let rows = offered.iter().map(|network| {
		let network = *network;
		let name = networks::label(network);
		let worth = value(network, wallet, holdings, &look);
		let detail = if network == wallet.network {
			Some(En.wallet_settings_home_network().to_owned())
		} else if supported.is_some_and(|supported| !supported.contains(&network)) {
			Some(En.wallet_settings_network_not_set_up().to_owned())
		} else {
			None
		};
		let selectable = network != wallet.network
			&& !saving
			&& (supported.is_none_or(|supported| supported.contains(&network))
				|| draft.contains(&network));
		let ticked = picked.contains(&network);
		let mark = if selectable {
			crate::components::calm_forms::check(
				En.wallet_settings_network_read(name),
				ticked,
				move |on| {
					state.networks_note.set(None);
					state.confirming.set(false);
					state.draft.update(|draft| {
						let mut next = draft.clone().unwrap_or_else(|| reading_of(page));
						next.retain(|seen| *seen != network);
						if on {
							next.push(network);
						}
						*draft = Some(next);
					});
				},
			)
		} else {
			View()
				.aria_hidden(true)
				.class("size-11 shrink-0 items-center justify-center")
				.children(ticked.then(|| Icon::Check.draw("size-4", INK_2)))
		};
		View()
			.test_id(format!(
				"wallet-settings-network-{}",
				networks::order(network)
			))
			.class("min-h-14 flex-row items-center gap-2 py-1")
			.child(mark)
			.child(
				View()
					.class("min-w-0 flex-1 gap-0.5")
					.child(Text(name.to_owned()).class("text-base font-semibold"))
					.children(detail.map(|detail| Text(detail).class("text-sm").class(TEXT_INK_2))),
			)
			.child(
				Text(worth)
					.class(FIGURES)
					.class("shrink-0 text-sm")
					.class(TEXT_INK_2),
			)
	});

	let others: Vec<WalletNetwork> = offered
		.iter()
		.copied()
		.filter(|network| !reading.contains(network))
		.collect();
	let looking = En.wallet_settings_looking_ahead(&networks::list(&others));
	let look_line = match &look {
		Look::Idle => None,
		Look::Loading => Some(calm::status(looking.clone())),
		Look::Loaded(preview) => {
			let found = found(preview, &reading, supported);
			let checked = checked(preview, &reading, supported);
			let (title, message) = if !found.is_empty() {
				(
					En.wallet_settings_found_title(&networks::list(&found)),
					En.wallet_settings_found_message().to_owned(),
				)
			} else if checked == 0 {
				(
					En.wallet_settings_nothing_title().to_owned(),
					En.wallet_settings_all_read().to_owned(),
				)
			} else {
				(
					En.wallet_settings_nothing_title().to_owned(),
					En.wallet_settings_nothing_message(checked),
				)
			};
			Some(
				View()
					.test_id("wallet-settings-look-result")
					.class("gap-0.5 rounded-lg px-3 py-2")
					.class(BG_MIST)
					.child(Status(title).class("text-base font-semibold"))
					.child(Text(message).class("text-sm").class(TEXT_INK_2)),
			)
		}
		Look::Failed { rate_limited } => {
			Some(note_view(Note::bad(if *rate_limited {
				En.wallet_settings_look_ahead_rate_limited().to_owned()
			} else {
				En.wallet_settings_look_ahead_failed().to_owned()
			})))
		}
	};
	let look_button = {
		let (session, entity_id, address) = (
			ctx.session.clone(),
			ctx.route.entity_id.clone(),
			wallet.address.clone(),
		);
		let reading = reading.clone();
		ledger_layout::quiet_action(&En.wallet_settings_look_ahead().to_owned(), Icon::Search)
			.test_id("wallet-settings-look-ahead")
			.class("self-start")
			.unavailable(if saving {
				Some(En.wallet_settings_networks_saving(&networks::list(&picked)))
			} else {
				(look == Look::Loading).then_some(looking)
			})
			.on_press(move || look_ahead(&session, &entity_id, &address, &reading, state))
	};

	let footer = if saving {
		calm::status(En.wallet_settings_networks_saving(&networks::list(&picked)))
	} else if confirming {
		let apply_ctx = (ctx.clone(), account.clone(), wallet.clone(), picked.clone());
		let names = networks::list(&dropping);
		let amount = networks::amounts(&sums).unwrap_or_default();
		View()
			.test_id("wallet-settings-remove")
			.class("gap-2 rounded-lg px-3 py-2")
			.class(BG_MIST)
			.child(Alert(En.wallet_settings_remove_title(&names)).class("text-base font-semibold"))
			.child(
				Text(En.wallet_settings_remove_message(&amount, &names))
					.class("text-sm")
					.class(TEXT_INK_2),
			)
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-x-3")
					.child(
						SketchPrimary(En.wallet_settings_remove_confirm().to_owned())
							.test_id("wallet-settings-remove-confirm")
							.on_press(move || {
								apply(
									&apply_ctx.0,
									&apply_ctx.1,
									&apply_ctx.2,
									&apply_ctx.3,
									page,
									state,
								);
							}),
					)
					.child(
						calm::action(En.wallet_settings_remove_cancel().to_owned())
							.on_press(move || state.confirming.set(false)),
					),
			)
	} else {
		let apply_ctx = (ctx.clone(), account.clone(), wallet.clone(), picked.clone());
		let needs_asking = !dropping.is_empty();
		calm::primary_with_reason(
			SketchPrimary(En.wallet_settings_networks_save().to_owned())
				.test_id("wallet-settings-networks-save")
				.unavailable((!changed).then(|| En.wallet_settings_networks_unchanged().to_owned()))
				.on_press(move || {
					if needs_asking {
						state.confirming.set(true);
					} else {
						apply(
							&apply_ctx.0,
							&apply_ctx.1,
							&apply_ctx.2,
							&apply_ctx.3,
							page,
							state,
						);
					}
				}),
			(!changed).then(|| En.wallet_settings_networks_unchanged().to_owned()),
		)
	};
	let count = i64::try_from(picked.len()).unwrap_or(i64::MAX);
	View()
		.test_id("wallet-settings-networks")
		.class("gap-2")
		.child(calm::section_heading(
			&En.wallet_settings_networks_title().to_owned(),
		))
		.child(View().class("gap-0").children(rows))
		.child(Status(En.wallet_settings_selected_count(count)).class("text-sm font-bold"))
		.child(
			Text(En.wallet_settings_networks_hint().to_owned())
				.class("text-sm")
				.class(TEXT_INK_3),
		)
		.child(look_button)
		.children(look_line)
		.child(footer)
		.children(
			(!saving)
				.then(|| state.networks_note.get().map(note_view))
				.flatten(),
		)
}

/// The networks the wallet reads, from the page's latest copy of it.
fn reading_of(page: super::State) -> Vec<WalletNetwork> {
	match page.loaded.get_untracked() {
		super::Loaded::Ready(shown) => networks::reading(&shown.wallet),
		_ => Vec::new(),
	}
}

fn look_ahead(
	session: &Session,
	entity_id: &str,
	address: &str,
	reading: &[WalletNetwork],
	state: State,
) {
	if state.look.get_untracked() == Look::Loading {
		return;
	}
	state.look.set(Look::Loading);
	let session = session.clone();
	let (entity_id, address, reading) =
		(entity_id.to_owned(), address.to_owned(), reading.to_vec());
	tasks::spawn(async move {
		let result = session
			.request(|client, token| {
				let (entity_id, address) = (entity_id.clone(), address.clone());
				async move { client.preview_wallet(&token, &entity_id, &address).await }
			})
			.await;
		if state.look.try_get_untracked().is_none() {
			return;
		}
		match result {
			Ok(preview) => {
				// Anything found is ticked, so saving reads it.
				let supported = state.supported.get_untracked();
				let found = found(&preview, &reading, supported.as_deref());
				if !found.is_empty() {
					state.draft.update(|draft| {
						let mut next = draft.clone().unwrap_or_else(|| reading.clone());
						for network in found {
							if !next.contains(&network) {
								next.push(network);
							}
						}
						*draft = Some(next);
					});
				}
				state.look.set(Look::Loaded(preview));
			}
			Err(error) => {
				if failure(&error).is_none() {
					return;
				}
				let rate_limited = matches!(
					error,
					SessionError::Request(openbudget_api::Error::Server {
						exception: Some(ServerException::WalletPreviewRateLimited),
						..
					})
				);
				state.look.set(Look::Failed { rate_limited });
			}
		}
	});
}

fn apply(
	ctx: &Context,
	account: &Account,
	wallet: &Wallet,
	picked: &[WalletNetwork],
	page: super::State,
	state: State,
) {
	let Some(wallet_id) = wallet.id.clone() else {
		return;
	};
	state.saving.set(true);
	state.confirming.set(false);
	state.networks_note.set(None);
	let session = ctx.session.clone();
	let ctx = ctx.clone();
	let account = account.clone();
	let picked = picked.to_vec();
	tasks::spawn(async move {
		let result = session
			.request(|client, token| {
				let (wallet_id, picked) = (wallet_id.clone(), picked.clone());
				async move {
					client
						.set_wallet_scan_networks(&token, &wallet_id, Some(&picked))
						.await
				}
			})
			.await;
		if state.saving.try_get_untracked().is_none() {
			return;
		}
		let note = match result {
			Ok(saved) => {
				super::refresh(&ctx, &account, page);
				state.draft.set(None);
				state.look.set(Look::Idle);
				if saved.sync_status == SyncStatus::Failed {
					Note::bad(En.wallet_settings_networks_read_failed(&networks::list(&picked)))
				} else {
					Note::good(En.wallet_settings_networks_saved().to_owned())
				}
			}
			Err(error) => {
				let Some(failure) = failure(&error) else {
					return;
				};
				// The edit stays, so it can be saved again.
				Note::bad(match failure {
					Failure::Offline => En.wallet_settings_networks_offline().to_owned(),
					_ => En.wallet_settings_networks_failed().to_owned(),
				})
			}
		};
		state.saving.set(false);
		state.networks_note.set(Some(note));
	});
}

#[cfg(test)]
mod tests {
	use super::*;

	fn wallet(scan: Option<Vec<WalletNetwork>>) -> Wallet {
		Wallet {
			id: Some("w".into()),
			entity_id: "home".into(),
			account_id: "a".into(),
			network: WalletNetwork::EthereumMainnet,
			address: "0xde0B295669a9FD93d5F28D9Ec85E40f4cb697BAe".into(),
			label: None,
			sync_status: SyncStatus::Synced,
			last_synced_at: None,
			scan_networks: scan,
			last_sync_error: None,
		}
	}

	fn holding(network: WalletNetwork, value: i64, code: &str) -> WalletHolding {
		serde_json::from_value(serde_json::json!({
			"id": format!("h-{network:?}-{code}"), "walletId": "w",
			"network": serde_json::to_value(network).unwrap(), "assetId": "native",
			"position": "available", "decimals": 18, "quantityRaw": "1", "isNft": false,
			"spamVerdict": "clean", "priceCurrencyCode": code, "valueMinor": value,
			"priceQuality": "live",
		}))
		.unwrap()
	}

	fn preview(rows: &[(WalletNetwork, i64, Option<&str>)]) -> WalletPreview {
		WalletPreview {
			network: WalletNetwork::EthereumMainnet,
			address: "0xde0B295669a9FD93d5F28D9Ec85E40f4cb697BAe".into(),
			networks: rows
				.iter()
				.map(|(network, count, error)| {
					WalletPreviewNetwork {
						network: *network,
						holding_count: *count,
						priced_holding_count: *count,
						value_minor: (*count > 0).then_some(100),
						value_currency_code: (*count > 0).then(|| "USD".into()),
						read_error: error.map(Into::into),
					}
				})
				.collect(),
			warnings: Vec::new(),
		}
	}

	const EVM: [WalletNetwork; 3] = [
		WalletNetwork::EthereumMainnet,
		WalletNetwork::BaseMainnet,
		WalletNetwork::ArbitrumOne,
	];

	#[test]
	fn offers_the_networks_read_ticked_and_supported_with_home_always_picked() {
		let wallet = wallet(Some(vec![
			WalletNetwork::EthereumMainnet,
			WalletNetwork::PolygonPos,
		]));
		// Polygon is read but no longer set up here: it stays on offer so it
		// can be unticked.
		assert_eq!(
			offered(&wallet, &[], Some(&EVM)),
			[
				WalletNetwork::EthereumMainnet,
				WalletNetwork::BaseMainnet,
				WalletNetwork::ArbitrumOne,
				WalletNetwork::PolygonPos,
			]
		);
		// The home network is picked even when the draft leaves it out.
		assert_eq!(
			picked(&wallet, &[WalletNetwork::BaseMainnet], Some(&EVM)),
			[WalletNetwork::EthereumMainnet, WalletNetwork::BaseMainnet]
		);
		// Without the server's list every EVM network is offered.
		assert_eq!(offered(&wallet, &[], None).len(), 7);
	}

	#[test]
	fn removing_a_network_that_holds_value_names_it_and_its_value_per_currency() {
		let wallet = wallet(Some(EVM.to_vec()));
		let holdings = [
			holding(WalletNetwork::BaseMainnet, 1_000, "USD"),
			holding(WalletNetwork::ArbitrumOne, 250, "USD"),
			holding(WalletNetwork::ArbitrumOne, 400, "EUR"),
		];
		let (dropping, sums) = leaving(&wallet, &holdings, &[WalletNetwork::EthereumMainnet]);
		assert_eq!(
			dropping,
			[WalletNetwork::BaseMainnet, WalletNetwork::ArbitrumOne]
		);
		assert_eq!(sums, [("USD".to_owned(), 1_250), ("EUR".to_owned(), 400)]);
		assert_eq!(
			networks::amounts(&sums).as_deref(),
			Some("USD $12.50 + EUR €4.00")
		);
	}

	#[test]
	fn removing_a_network_that_holds_nothing_needs_no_question() {
		let wallet = wallet(Some(EVM.to_vec()));
		let (dropping, sums) = leaving(
			&wallet,
			&[holding(WalletNetwork::EthereumMainnet, 1_000, "USD")],
			&[WalletNetwork::EthereumMainnet],
		);
		assert!(dropping.is_empty());
		assert!(sums.is_empty());
	}

	#[test]
	fn look_ahead_finds_only_readable_networks_with_something_on_them() {
		let reading = [WalletNetwork::EthereumMainnet];
		let preview = preview(&[
			(WalletNetwork::EthereumMainnet, 3, None),
			(WalletNetwork::BaseMainnet, 2, None),
			(WalletNetwork::ArbitrumOne, 0, None),
			(WalletNetwork::OpMainnet, 4, Some("timeout")),
			(WalletNetwork::PolygonPos, 1, None),
		]);
		let supported = [
			WalletNetwork::EthereumMainnet,
			WalletNetwork::BaseMainnet,
			WalletNetwork::ArbitrumOne,
			WalletNetwork::OpMainnet,
		];
		assert_eq!(
			found(&preview, &reading, Some(&supported)),
			[WalletNetwork::BaseMainnet]
		);
		assert_eq!(checked(&preview, &reading, Some(&supported)), 3);
		// Every network already read: nothing else to check.
		assert_eq!(
			checked(
				&preview,
				&[
					WalletNetwork::EthereumMainnet,
					WalletNetwork::BaseMainnet,
					WalletNetwork::ArbitrumOne,
					WalletNetwork::OpMainnet,
				],
				Some(&supported)
			),
			0
		);
	}

	#[test]
	fn a_blank_or_unchanged_name_cannot_be_saved() {
		assert_eq!(
			name_reason("  ", "Cold storage", false).as_deref(),
			Some("Type a name to save it.")
		);
		assert_eq!(
			name_reason(" Cold storage ", "Cold storage", false).as_deref(),
			Some("Change the name to save it.")
		);
		assert_eq!(
			name_reason("Hot wallet", "Cold storage", true).as_deref(),
			Some("Saving the name now.")
		);
		assert_eq!(name_reason("Hot wallet", "Cold storage", false), None);
	}
}
