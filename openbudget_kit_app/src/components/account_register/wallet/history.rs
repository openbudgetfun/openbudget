//! A wallet's transactions as the chain recorded them, with the person's
//! own category, tags and note on each, and its realised figures per tax
//! year.
//!
//! Each is read on its own, the first time it is opened: when either can't
//! be loaded, it says so in its own section and the rest of the page stays.
//! Nothing here moves money. The notes are OpenBudget's own and never change
//! the wallet.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::WalletTaxYearSummary;
use openbudget_api::WalletTransaction;
use openbudget_api::WalletTransactionMetadata;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::networks;
use crate::components::balances::named_amount;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::intake::Failure;
use crate::components::intake::failure;
use crate::remember_keyed;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::*;

/// How many transactions one page asks for. The server allows 1 to 200.
pub(super) const PAGE: u32 = 50;

/// The most tags one transaction holds, as the server allows.
const MAX_TAGS: usize = 20;

/// The longest tag, in characters, as the server allows.
const MAX_TAG_LENGTH: usize = 50;

#[derive(Clone, Debug, Default, PartialEq)]
enum Older {
	#[default]
	Idle,
	Loading,
	Failed,
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Txs {
	/// Not opened yet, so not asked for.
	#[default]
	NotAsked,
	Loading,
	Failed(Failure),
	Ready {
		items: Vec<WalletTransaction>,
		/// Whether the server may hold older ones.
		more: bool,
		older: Older,
	},
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Years {
	#[default]
	NotAsked,
	Loading,
	Failed,
	Ready(Vec<WalletTaxYearSummary>),
}

/// The notes being edited on one transaction.
#[derive(Clone, Debug, Default, PartialEq)]
struct Draft {
	id: String,
	category: String,
	tags: String,
	memo: String,
	saving: bool,
	problem: Option<String>,
}

#[derive(Clone, Copy)]
pub(super) struct State {
	txs: RwSignal<Txs>,
	years: RwSignal<Years>,
	search: RwSignal<String>,
	needs_category: RwSignal<bool>,
	draft: RwSignal<Option<Draft>>,
	/// What the last save said, when it said something good.
	saved: RwSignal<Option<String>>,
	/// Whether each part is open; kept across reads of the wallet.
	open_txs: RwSignal<bool>,
	open_years: RwSignal<bool>,
}

/// The history's state for one wallet. What is open is read again once per
/// `revision`: a new read of the wallet bumps it, so new transactions show.
pub(super) fn state(session: &Session, wallet_id: &str, revision: u64) -> State {
	let open = (session.generation(), wallet_id);
	let key = (session.generation(), wallet_id, revision);
	let state = State {
		txs: remember_keyed(&(key, "wallet-txs"), Txs::default),
		years: remember_keyed(&(key, "wallet-years"), Years::default),
		search: remember_keyed(&(key, "wallet-tx-search"), String::new),
		needs_category: remember_keyed(&(key, "wallet-tx-needs-category"), || false),
		draft: remember_keyed(&(key, "wallet-tx-draft"), || None::<Draft>),
		saved: remember_keyed(&(key, "wallet-tx-saved"), || None::<String>),
		open_txs: remember_keyed(&(open, "wallet-txs-open"), || false),
		open_years: remember_keyed(&(open, "wallet-years-open"), || false),
	};
	remember_keyed(&(key, "wallet-history-load"), || {
		if state.open_txs.get_untracked() {
			load_transactions(session, wallet_id, state);
		}
		if state.open_years.get_untracked() {
			load_years(session, wallet_id, state);
		}
		true
	});
	state
}

fn load_transactions(session: &Session, wallet_id: &str, state: State) {
	state.txs.set(Txs::Loading);
	let session = session.clone();
	let wallet_id = wallet_id.to_owned();
	tasks::spawn(async move {
		let result = session
			.request(|client, token| {
				let wallet_id = wallet_id.clone();
				async move {
					client
						.list_wallet_transactions(&token, &wallet_id, None, Some(PAGE))
						.await
				}
			})
			.await;
		let next = match result {
			Ok(items) => {
				Txs::Ready {
					more: has_more(&items),
					items,
					older: Older::Idle,
				}
			}
			Err(error) => {
				match failure(&error) {
					Some(failure) => Txs::Failed(failure),
					None => return,
				}
			}
		};
		if state.txs.try_get_untracked().is_some() {
			state.txs.set(next);
		}
	});
}

/// Whether a page this full may have older transactions behind it.
pub(super) fn has_more(page: &[WalletTransaction]) -> bool {
	page.len() >= PAGE as usize && cursor(page).is_some()
}

/// Where the next page starts: the oldest time on this one. The server
/// pages by time alone, so untimed transactions only come on the first.
pub(super) fn cursor(items: &[WalletTransaction]) -> Option<String> {
	items.iter().rev().find_map(|item| item.occurred_at.clone())
}

fn load_older(session: &Session, wallet_id: &str, state: State) {
	let Txs::Ready { items, .. } = state.txs.get_untracked() else {
		return;
	};
	let Some(before) = cursor(&items) else {
		return;
	};
	state.txs.update(|txs| {
		if let Txs::Ready { older, .. } = txs {
			*older = Older::Loading;
		}
	});
	let session = session.clone();
	let wallet_id = wallet_id.to_owned();
	tasks::spawn(async move {
		let result = session
			.request(|client, token| {
				let (wallet_id, before) = (wallet_id.clone(), before.clone());
				async move {
					client
						.list_wallet_transactions(&token, &wallet_id, Some(&before), Some(PAGE))
						.await
				}
			})
			.await;
		if state.txs.try_get_untracked().is_none() {
			return;
		}
		match result {
			Ok(page) => {
				state.txs.update(|txs| {
					if let Txs::Ready { items, more, older } = txs {
						*more = has_more(&page);
						for item in page {
							if !items.iter().any(|seen| seen.id == item.id) {
								items.push(item);
							}
						}
						*older = Older::Idle;
					}
				});
			}
			Err(error) => {
				if failure(&error).is_some() {
					state.txs.update(|txs| {
						if let Txs::Ready { older, .. } = txs {
							*older = Older::Failed;
						}
					});
				}
			}
		}
	});
}

fn load_years(session: &Session, wallet_id: &str, state: State) {
	state.years.set(Years::Loading);
	let session = session.clone();
	let wallet_id = wallet_id.to_owned();
	tasks::spawn(async move {
		let result = session
			.request(|client, token| {
				let wallet_id = wallet_id.clone();
				async move {
					client
						.list_wallet_tax_year_summaries(&token, &wallet_id)
						.await
				}
			})
			.await;
		let next = match result {
			Ok(years) => Years::Ready(years),
			Err(error) => {
				if failure(&error).is_none() {
					return;
				}
				Years::Failed
			}
		};
		if state.years.try_get_untracked().is_some() {
			state.years.set(next);
		}
	});
}

/// The tags typed into one field, split at commas, trimmed, without blanks
/// or repeats, or why they can't be saved.
pub(super) fn parse_tags(text: &str) -> Result<Vec<String>, String> {
	let mut tags: Vec<String> = Vec::new();
	for raw in text.split(',') {
		let tag = raw.trim();
		if tag.is_empty() {
			continue;
		}
		if tag.chars().count() > MAX_TAG_LENGTH {
			return Err(En.wallet_transaction_tag_too_long().to_owned());
		}
		if !tags.iter().any(|seen| seen == tag) {
			tags.push(tag.to_owned());
		}
	}
	if tags.len() > MAX_TAGS {
		return Err(En.wallet_transaction_too_many_tags().to_owned());
	}
	Ok(tags)
}

/// Whether `item` matches the search, in its description, kind, category,
/// tags or note, and the category filter.
pub(super) fn matches(item: &WalletTransaction, search: &str, needs_category: bool) -> bool {
	if needs_category
		&& item
			.category
			.as_deref()
			.is_some_and(|c| !c.trim().is_empty())
	{
		return false;
	}
	let needle = search.trim().to_lowercase();
	if needle.is_empty() {
		return true;
	}
	let found = |text: Option<&str>| text.is_some_and(|text| text.to_lowercase().contains(&needle));
	found(item.description.as_deref())
		|| found(item.tx_type.as_deref())
		|| found(item.category.as_deref())
		|| found(item.memo.as_deref())
		|| item
			.tags
			.iter()
			.flatten()
			.any(|tag| tag.to_lowercase().contains(&needle))
}

/// What a transaction is called on its row.
pub(super) fn title(item: &WalletTransaction) -> String {
	[item.description.as_deref(), item.tx_type.as_deref()]
		.into_iter()
		.flatten()
		.map(str::trim)
		.find(|text| !text.is_empty())
		.map_or_else(
			|| En.wallet_transaction_untitled().to_owned(),
			str::to_owned,
		)
}

/// A realised result as words, never as a bare sign: "Gain USD $5.00".
pub(super) fn gain_or_loss(minor: i64, code: &str) -> String {
	let amount = named_amount(
		i64::try_from(minor.unsigned_abs()).unwrap_or(i64::MAX),
		code,
	);
	if minor < 0 {
		En.wallet_transaction_loss(&amount)
	} else {
		En.wallet_transaction_gain(&amount)
	}
}

/// The day a transaction happened, or that the reader couldn't tell.
fn day(at: Option<&str>) -> String {
	at.and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
		.map_or_else(
			|| En.wallet_transaction_undated().to_owned(),
			|at| {
				crate::components::calendar::date_label(at.with_timezone(&chrono::Utc).date_naive())
			},
		)
}

/// The tax year starting in `year`, named the way the budget's year runs:
/// "2026" for a calendar year, "2026–27" for one that crosses a new year.
pub(super) fn tax_year(year: i32, end_month: i32, end_day: i32) -> String {
	let span = if end_month == 12 && end_day == 31 {
		year.to_string()
	} else {
		format!("{year}–{:02}", (year + 1).rem_euclid(100))
	};
	En.wallet_tax_year_label(&span)
}

/// Show or Hide for one part, which asks for it the first time it opens.
fn disclosure(
	open: RwSignal<bool>,
	labels: (String, String),
	test_id: &str,
	load: impl Fn() + Send + Sync + 'static,
) -> Element {
	let is_open = open.get();
	crate::components::calm_forms::disclosure(if is_open { &labels.1 } else { &labels.0 }, is_open)
		.test_id(test_id.to_owned())
		.class("self-start")
		.on_press(move || {
			let next = !open.get_untracked();
			open.set(next);
			if next {
				load();
			}
		})
}

pub(super) fn transactions_section(session: &Session, wallet_id: &str, state: State) -> Element {
	let toggle = {
		let (session, wallet_id) = (session.clone(), wallet_id.to_owned());
		disclosure(
			state.open_txs,
			(
				En.wallet_transactions_show().to_owned(),
				En.wallet_transactions_hide().to_owned(),
			),
			"wallet-transactions-toggle",
			move || {
				if matches!(state.txs.get_untracked(), Txs::NotAsked) {
					load_transactions(&session, &wallet_id, state);
				}
			},
		)
	};
	let body = if !state.open_txs.get() {
		None
	} else {
		Some(match state.txs.get() {
			Txs::NotAsked | Txs::Loading => {
				calm::status(En.wallet_transactions_loading().to_owned())
			}
			Txs::Failed(failure) => {
				let retry = (session.clone(), wallet_id.to_owned());
				View()
					.class("flex-row flex-wrap items-center gap-x-3")
					.child(
						Alert(match failure {
							Failure::Offline => En.wallet_transactions_offline().to_owned(),
							_ => En.wallet_transactions_failed().to_owned(),
						})
						.class("min-w-0 shrink text-base"),
					)
					.child(
						calm::action("Try again")
							.test_id("wallet-transactions-retry")
							.on_press(move || load_transactions(&retry.0, &retry.1, state)),
					)
			}
			Txs::Ready { items, .. } if items.is_empty() => {
				calm::empty(En.wallet_transactions_empty().to_owned(), None)
			}
			Txs::Ready { items, more, older } => {
				ready(session, wallet_id, state, &items, more, older)
			}
		})
	};
	View()
		.test_id("wallet-transactions")
		.class("gap-2")
		.child(calm::section_heading(
			&En.wallet_transactions_title().to_owned(),
		))
		.child(
			Text(En.wallet_transactions_hint().to_owned())
				.class("text-sm")
				.class(TEXT_INK_3),
		)
		.child(toggle)
		.children(body)
}

fn ready(
	session: &Session,
	wallet_id: &str,
	state: State,
	items: &[WalletTransaction],
	more: bool,
	older: Older,
) -> Element {
	let search = state.search.get();
	let needs_category = state.needs_category.get();
	let search_field = crate::components::sketch::sketch_input(
		TextInput()
			.aria_label(En.wallet_transactions_search().to_owned())
			.placeholder(En.wallet_transactions_search().to_owned())
			.value(search.clone())
			.test_id("wallet-transactions-search")
			.on_change(move |value| state.search.set(value.to_owned())),
	);
	let filter = View()
		.class("flex-row items-center gap-1")
		.child(crate::components::calm_forms::check(
			En.wallet_transactions_needs_category().to_owned(),
			needs_category,
			move |on| state.needs_category.set(on),
		))
		.child(
			Text(En.wallet_transactions_needs_category().to_owned())
				.aria_hidden(true)
				.class("text-sm"),
		);
	let shown: Vec<&WalletTransaction> = items
		.iter()
		.filter(|item| matches(item, &search, needs_category))
		.collect();
	let draft = state.draft.get();
	let list = if shown.is_empty() {
		Text(En.wallet_transactions_no_match().to_owned())
			.test_id("wallet-transactions-no-match")
			.class("text-base")
	} else {
		View()
			.role(Role::List)
			.aria_label(En.wallet_transactions_title().to_owned())
			.children(shown.iter().map(|item| {
				let editing = draft.as_ref().filter(|draft| draft.id == item.id);
				row(session, item, editing.cloned(), state)
			}))
	};
	let older_line = match older {
		Older::Loading => {
			Some(calm::status(
				En.wallet_transactions_loading_older().to_owned(),
			))
		}
		Older::Failed => {
			Some(
				Alert(En.wallet_transactions_older_failed().to_owned())
					.class("text-base")
					.class(TEXT_OVERSPENT_PEN),
			)
		}
		Older::Idle => None,
	};
	let older_button = (more && older != Older::Loading).then(|| {
		let (session, wallet_id) = (session.clone(), wallet_id.to_owned());
		calm::action(En.wallet_transactions_older().to_owned())
			.test_id("wallet-transactions-older")
			.class("self-start")
			.on_press(move || load_older(&session, &wallet_id, state))
	});
	View()
		.class("gap-2")
		.child(search_field)
		.child(filter)
		.children(
			state
				.saved
				.get()
				.map(|saved| Status(saved).class("text-base")),
		)
		.child(list)
		.children(older_line)
		.children(older_button)
}

fn row(
	session: &Session,
	item: &WalletTransaction,
	editing: Option<Draft>,
	state: State,
) -> Element {
	let name = title(item);
	let when = format!(
		"{} · {}",
		day(item.occurred_at.as_deref()),
		networks::label(item.network)
	);
	let category = item
		.category
		.clone()
		.filter(|category| !category.trim().is_empty());
	let tags = item.tags.clone().unwrap_or_default().join(", ");
	let realised = item
		.realized_pnl_minor
		.zip(item.pnl_currency_code.as_deref())
		.map(|(minor, code)| gain_or_loss(minor, code));
	let mut phrase = vec![name.clone(), when.clone()];
	phrase.push(
		category
			.clone()
			.unwrap_or_else(|| En.wallet_transaction_no_category().to_owned()),
	);
	if !tags.is_empty() {
		phrase.push(En.wallet_transaction_tags(&tags));
	}
	phrase.extend(item.memo.clone());
	phrase.extend(realised.clone());
	let details = View()
		.class("min-w-0 flex-1 gap-0.5")
		.child(Text(name.clone()).class("text-base font-semibold"))
		.child(Text(when).class("text-sm").class(TEXT_INK_2))
		.child(
			Text(
				category
					.clone()
					.unwrap_or_else(|| En.wallet_transaction_no_category().to_owned()),
			)
			.class("text-sm")
			.class(tone_class(
				"text",
				if category.is_some() {
					INK_2
				} else {
					NEEDS_MONEY_PEN
				},
			)),
		)
		.children((!tags.is_empty()).then(|| {
			Text(En.wallet_transaction_tags(&tags))
				.class("text-sm")
				.class(TEXT_INK_2)
		}))
		.children(
			item.memo
				.clone()
				.map(|memo| Text(memo).class("text-sm").class(TEXT_INK_2)),
		);
	let summary = View()
		.class("min-w-0 flex-1 flex-row items-start justify-between gap-3")
		.child(details)
		.children(realised.map(|realised| Text(realised).class(FIGURES).class("shrink-0 text-sm")));
	let summary = calm::spoken(summary, phrase.join(", "));
	let open = {
		let item = item.clone();
		move || {
			state.saved.set(None);
			state.draft.set(Some(Draft {
				id: item.id.clone(),
				category: item.category.clone().unwrap_or_default(),
				tags: item.tags.clone().unwrap_or_default().join(", "),
				memo: item.memo.clone().unwrap_or_default(),
				saving: false,
				problem: None,
			}));
		}
	};
	let edit = editing.is_none().then(|| {
		Pressable(En.wallet_transaction_edit_label(&name))
			.test_id(format!("wallet-transaction-edit-{}", item.id))
			.class(BODY)
			.class("min-h-11 min-w-11 shrink-0 justify-center rounded-lg px-2")
			.class(HOVER_BG_MIST)
			.child(
				Text(En.wallet_transaction_edit().to_owned())
					.aria_hidden(true)
					.class("text-sm font-semibold")
					.class(TEXT_BALLPOINT),
			)
			.on_press(open)
	});
	View()
		.role(Role::ListItem)
		.test_id(format!("wallet-transaction-{}", item.id))
		.class("relative gap-2 py-2")
		.child(calm::row_rule(calm::Rule::Light))
		.child(
			View()
				.class("flex-row items-start gap-2")
				.child(summary)
				.children(edit),
		)
		.children(editing.map(|draft| editor(session, draft, state)))
}

fn field(
	label: String,
	value: String,
	change: impl Fn(&mut Draft, String) + Send + Sync + 'static,
	state: State,
	busy: bool,
) -> Element {
	let input = TextInput()
		.aria_label(label.clone())
		.value(value)
		.enabled(!busy)
		.on_change(move |value| {
			let value = value.to_owned();
			state.draft.update(|draft| {
				if let Some(draft) = draft {
					draft.problem = None;
					change(draft, value);
				}
			});
		});
	View()
		.class("min-w-0 gap-1")
		.child(Text(label).aria_hidden(true).class("text-sm font-semibold"))
		.child(crate::components::sketch::sketch_input(input))
}

fn editor(session: &Session, draft: Draft, state: State) -> Element {
	let busy = draft.saving;
	let save = {
		let session = session.clone();
		move || save(&session, state)
	};
	View()
		.test_id("wallet-transaction-editor")
		.class("gap-2 rounded-lg px-3 py-2")
		.class(BG_MIST)
		.child(field(
			En.wallet_transaction_category().to_owned(),
			draft.category.clone(),
			|draft, value| draft.category = value,
			state,
			busy,
		))
		.child(field(
			En.wallet_transaction_tags_field().to_owned(),
			draft.tags.clone(),
			|draft, value| draft.tags = value,
			state,
			busy,
		))
		.child(field(
			En.wallet_transaction_memo().to_owned(),
			draft.memo.clone(),
			|draft, value| draft.memo = value,
			state,
			busy,
		))
		.children(
			draft
				.problem
				.clone()
				.map(|problem| Alert(problem).class("text-base").class(TEXT_OVERSPENT_PEN)),
		)
		.child(
			View()
				.class("flex-row flex-wrap items-center gap-x-3")
				.child(
					calm::action(En.wallet_transaction_save().to_owned())
						.test_id("wallet-transaction-save")
						.unavailable(busy.then(|| En.wallet_transaction_saving().to_owned()))
						.on_press(save),
				)
				.child(
					calm::action(En.wallet_transaction_cancel().to_owned())
						.unavailable(busy.then(|| En.wallet_transaction_saving().to_owned()))
						.on_press(move || state.draft.set(None)),
				),
		)
}

fn save(session: &Session, state: State) {
	let Some(draft) = state.draft.get_untracked() else {
		return;
	};
	if draft.saving {
		return;
	}
	let tags = match parse_tags(&draft.tags) {
		Ok(tags) => tags,
		Err(problem) => {
			state.draft.update(|draft| {
				if let Some(draft) = draft {
					draft.problem = Some(problem);
				}
			});
			return;
		}
	};
	state.draft.update(|draft| {
		if let Some(draft) = draft {
			draft.saving = true;
			draft.problem = None;
		}
	});
	let session = session.clone();
	tasks::spawn(async move {
		let result = session
			.request(|client, token| {
				let (draft, tags) = (draft.clone(), tags.clone());
				async move {
					// An empty field clears the note; the server trims.
					let metadata = WalletTransactionMetadata {
						category: Some(draft.category.trim()),
						tags: Some(&tags),
						memo: Some(draft.memo.trim()),
					};
					client
						.update_wallet_transaction_metadata(&token, &draft.id, &metadata)
						.await
				}
			})
			.await;
		if state.draft.try_get_untracked().is_none() {
			return;
		}
		match result {
			Ok(updated) => {
				state.txs.update(|txs| {
					if let Txs::Ready { items, .. } = txs
						&& let Some(item) = items.iter_mut().find(|item| item.id == updated.id)
					{
						*item = updated;
					}
				});
				state.draft.set(None);
				state
					.saved
					.set(Some(En.wallet_transaction_saved().to_owned()));
			}
			Err(error) => {
				let Some(failure) = failure(&error) else {
					return;
				};
				state.draft.update(|draft| {
					if let Some(draft) = draft {
						draft.saving = false;
						draft.problem = Some(match failure {
							Failure::Offline => En.wallet_transaction_save_offline().to_owned(),
							_ => En.wallet_transaction_save_failed().to_owned(),
						});
					}
				});
			}
		}
	});
}

pub(super) fn tax_years_section(
	session: &Session,
	wallet_id: &str,
	entity_id: &str,
	state: State,
) -> Element {
	let (end_month, end_day) = session.budget_entity(entity_id).map_or((12, 31), |entity| {
		(entity.fiscal_year_end_month, entity.fiscal_year_end_day)
	});
	let toggle = {
		let (session, wallet_id) = (session.clone(), wallet_id.to_owned());
		disclosure(
			state.open_years,
			(
				En.wallet_tax_years_show().to_owned(),
				En.wallet_tax_years_hide().to_owned(),
			),
			"wallet-tax-years-toggle",
			move || {
				if matches!(state.years.get_untracked(), Years::NotAsked) {
					load_years(&session, &wallet_id, state);
				}
			},
		)
	};
	let body = if !state.open_years.get() {
		None
	} else {
		Some(match state.years.get() {
			Years::NotAsked | Years::Loading => {
				calm::status(En.wallet_transactions_loading().to_owned())
			}
			Years::Failed => {
				let retry = (session.clone(), wallet_id.to_owned());
				View()
					.class("flex-row flex-wrap items-center gap-x-3")
					.child(
						Alert(En.wallet_tax_years_failed().to_owned())
							.class("min-w-0 shrink text-base"),
					)
					.child(
						calm::action("Try again")
							.test_id("wallet-tax-years-retry")
							.on_press(move || load_years(&retry.0, &retry.1, state)),
					)
			}
			Years::Ready(years) if years.is_empty() => {
				calm::empty(En.wallet_tax_years_empty().to_owned(), None)
			}
			Years::Ready(years) => {
				View()
					.role(Role::List)
					.aria_label(En.wallet_tax_years_title().to_owned())
					.children(
						years
							.iter()
							.map(|year| tax_year_row(year, end_month, end_day)),
					)
			}
		})
	};
	View()
		.test_id("wallet-tax-years")
		.class("gap-2")
		.child(calm::section_heading(
			&En.wallet_tax_years_title().to_owned(),
		))
		.child(
			Text(En.wallet_tax_years_hint().to_owned())
				.class("text-sm")
				.class(TEXT_INK_3),
		)
		.child(toggle)
		.children(body)
}

/// One year's figures in one currency.
pub(super) fn tax_year_lines(year: &WalletTaxYearSummary) -> [(String, String); 3] {
	let code = &year.pnl_currency_code;
	[
		(
			En.wallet_tax_year_proceeds().to_owned(),
			named_amount(year.proceeds_minor, code),
		),
		(
			En.wallet_tax_year_cost().to_owned(),
			named_amount(year.cost_basis_minor, code),
		),
		(
			En.wallet_tax_year_realised().to_owned(),
			gain_or_loss(year.realized_pnl_minor, code),
		),
	]
}

fn tax_year_row(year: &WalletTaxYearSummary, end_month: i32, end_day: i32) -> Element {
	let label = tax_year(year.tax_year, end_month, end_day);
	let count = En.wallet_tax_year_count(year.transaction_count);
	let lines = tax_year_lines(year);
	let phrase = std::iter::once(format!("{label}, {}, {count}", year.pnl_currency_code))
		.chain(lines.iter().map(|(name, value)| format!("{name} {value}")))
		.collect::<Vec<_>>()
		.join(", ");
	let view = View()
		.role(Role::ListItem)
		.test_id(format!(
			"wallet-tax-year-{}-{}",
			year.tax_year, year.pnl_currency_code
		))
		.class("relative gap-1 py-2")
		.child(calm::row_rule(calm::Rule::Light))
		.child(
			View()
				.class("flex-row flex-wrap items-center justify-between gap-x-3")
				.child(Text(label).class("text-base font-semibold"))
				.child(
					Text(format!("{} · {count}", year.pnl_currency_code))
						.class("text-sm")
						.class(TEXT_INK_2),
				),
		)
		.children(lines.into_iter().map(|(name, value)| {
			View()
				.class("flex-row flex-wrap items-center justify-between gap-x-3")
				.child(Text(name).class("text-sm").class(TEXT_INK_2))
				.child(Text(value).class(FIGURES).class("text-sm"))
		}));
	calm::spoken(view, phrase)
}

#[cfg(test)]
mod tests {
	use openbudget_api::WalletNetwork;

	use super::*;

	fn tx(id: &str, at: Option<&str>) -> WalletTransaction {
		WalletTransaction {
			id: id.into(),
			wallet_id: "w".into(),
			network: WalletNetwork::SolanaMainnet,
			signature: format!("sig-{id}"),
			occurred_at: at.map(Into::into),
			description: Some("Swap SOL for USDC".into()),
			tx_type: Some("swap".into()),
			category: None,
			tags: Some(vec!["trading".into()]),
			memo: Some("Rebalance".into()),
			pnl_currency_code: Some("USD".into()),
			cost_basis_minor: Some(1_000),
			proceeds_minor: Some(1_500),
			realized_pnl_minor: Some(500),
		}
	}

	#[test]
	fn tags_are_split_trimmed_and_kept_within_the_servers_limits() {
		assert_eq!(
			parse_tags(" trading, tax ,, trading,").unwrap(),
			["trading", "tax"]
		);
		assert_eq!(parse_tags("").unwrap(), Vec::<String>::new());
		let many = (0..21)
			.map(|n| format!("t{n}"))
			.collect::<Vec<_>>()
			.join(",");
		assert_eq!(parse_tags(&many).unwrap_err(), "Use 20 tags or fewer.");
		assert_eq!(
			parse_tags(&"x".repeat(51)).unwrap_err(),
			"Keep each tag to 50 characters or fewer."
		);
		assert!(parse_tags(&"é".repeat(50)).is_ok());
	}

	#[test]
	fn search_looks_in_every_note_and_the_filter_keeps_uncategorised_ones() {
		let mut item = tx("1", Some("2026-12-01T00:00:00Z"));
		assert!(matches(&item, "", false));
		assert!(matches(&item, "swap", false));
		assert!(matches(&item, "TRADING", false));
		assert!(matches(&item, "rebalance", false));
		assert!(!matches(&item, "rent", false));
		assert!(matches(&item, "", true));
		item.category = Some("Investments".into());
		assert!(matches(&item, "invest", false));
		assert!(!matches(&item, "", true));
		item.category = Some("  ".into());
		assert!(matches(&item, "", true));
	}

	#[test]
	fn paging_starts_from_the_oldest_time_and_stops_on_a_short_page() {
		let mut page: Vec<_> = (0..PAGE)
			.map(|n| tx(&n.to_string(), Some("2026-12-01T00:00:00Z")))
			.collect();
		page.last_mut().unwrap().occurred_at = Some("2026-11-01T00:00:00Z".into());
		assert!(has_more(&page));
		assert_eq!(cursor(&page).as_deref(), Some("2026-11-01T00:00:00Z"));
		// Untimed rows come last on the first page and never set the cursor.
		page.push(tx("untimed", None));
		assert_eq!(cursor(&page).as_deref(), Some("2026-11-01T00:00:00Z"));
		assert!(!has_more(&page[..10]));
		assert!(!has_more(&[tx("u", None)]));
	}

	#[test]
	fn a_transaction_is_named_by_its_description_then_its_kind() {
		let mut item = tx("1", None);
		assert_eq!(title(&item), "Swap SOL for USDC");
		item.description = Some(" ".into());
		assert_eq!(title(&item), "swap");
		item.tx_type = None;
		assert_eq!(title(&item), "Transaction");
		assert_eq!(day(None), "Date unknown");
		assert_eq!(day(Some("2026-12-01T10:00:00.000Z")), "1 Dec 2026");
	}

	#[test]
	fn results_read_as_a_gain_or_a_loss_with_their_currency() {
		assert_eq!(gain_or_loss(500, "USD"), "Gain USD $5.00");
		assert_eq!(gain_or_loss(-1_250, "GBP"), "Loss GBP £12.50");
		assert_eq!(gain_or_loss(0, "USD"), "Gain USD $0.00");
	}

	#[test]
	fn tax_years_are_named_the_way_the_budgets_year_runs() {
		assert_eq!(tax_year(2026, 12, 31), "Tax year 2026");
		assert_eq!(tax_year(2025, 4, 5), "Tax year 2025–26");
		assert_eq!(tax_year(2099, 3, 31), "Tax year 2099–00");
	}

	#[test]
	fn a_tax_year_shows_its_own_figures_in_its_own_currency() {
		let year = WalletTaxYearSummary {
			wallet_id: "w".into(),
			tax_year: 2026,
			transaction_count: 3,
			pnl_currency_code: "USD".into(),
			realized_pnl_minor: -2_000,
			proceeds_minor: 8_000,
			cost_basis_minor: 10_000,
		};
		assert_eq!(
			tax_year_lines(&year),
			[
				("Proceeds".to_owned(), "USD $80.00".to_owned()),
				("Cost basis".to_owned(), "USD $100.00".to_owned()),
				(
					"Realised gain or loss".to_owned(),
					"Loss USD $20.00".to_owned()
				),
			]
		);
	}
}
