//! A watched wallet's account: what it is worth, what it holds, how each
//! network was last read, its transactions with the person's own notes,
//! its realised figures per tax year, and three actions: Read again,
//! Wallet settings and Stop watching.
//!
//! It is not a register. A wallet's value comes from reading the chain, not
//! from transactions, and its account is off budget, so nothing here can
//! move money or change what is ready to assign.

use leptoskit::native::FocusRequest;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::InkShape;
use openbudget_api::Account;
use openbudget_api::Entity;
use openbudget_api::FxQuoteView;
use openbudget_api::HoldingPosition;
use openbudget_api::HoldingVerdict;
use openbudget_api::PriceQuality;
use openbudget_api::SpamVerdict;
use openbudget_api::SyncStatus;
use openbudget_api::Wallet;
use openbudget_api::WalletHolding;
use openbudget_api::WalletNetwork;
use openbudget_api::WalletSyncResult;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::convert_minor_units;
use openbudget_money::currency_decimals_for_code;

use super::Context;
use super::table;
use crate::components::balances::budget_amount;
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
use crate::routes::Accounts;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::services::wallet_address::breakable;
use crate::services::wallet_address::short;
use crate::theme::*;

mod history;
mod networks;
#[cfg(test)]
mod screens_tests;
mod settings;

/// The sheet that confirms Stop watching.
pub(super) const STOP_SHEET: &str = "stop-watching";

/// The line that says what a watched wallet is, and is not.
pub(super) const READ_ONLY: &str = "Watch only. OpenBudget reads what this address holds: it can't move this money, and watching it doesn't prove the wallet is yours. It's kept outside your budget.";

/// A price older than this is shown with its age.
const STALE_PRICE_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Clone, Default)]
enum Loaded {
	#[default]
	Loading,
	Ready(Box<Shown>),
	/// The account carries no wallet now.
	Unwatched,
	Failed(Failure),
}

#[derive(Clone)]
struct Shown {
	wallet: Wallet,
	holdings: Vec<WalletHolding>,
	rate: Rate,
}

/// How the wallet's value reaches the budget's currency.
#[derive(Clone, Debug)]
enum Rate {
	/// The wallet is valued in the budget's currency already.
	Same,
	Quoted(FxQuoteView),
	/// No rate could be had: the value stays in its own currency.
	Missing,
}

/// Where Read again stands.
#[derive(Clone, Debug, Default, PartialEq)]
enum Read {
	#[default]
	Idle,
	Reading,
	Done(String),
	Failed(Failure),
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Stop {
	#[default]
	Asking,
	Stopping,
	Failed(Failure),
}

#[derive(Clone, Copy)]
struct State {
	loaded: RwSignal<Loaded>,
	read: RwSignal<Read>,
	stop: RwSignal<Stop>,
	full_address: RwSignal<bool>,
	/// Whether the holdings hidden as spam are listed too.
	show_hidden: RwSignal<bool>,
	/// Where the last Hide or Count it stands.
	verdict: RwSignal<Verdict>,
	/// Bumped after every change the server made to the wallet, so the parts
	/// read on their own (network states, transactions, tax years) read
	/// again.
	revision: RwSignal<u64>,
}

/// Where a person's own call on a holding stands.
#[derive(Clone, Debug, Default, PartialEq)]
enum Verdict {
	#[default]
	Idle,
	Saving,
	Failed(Failure),
}

/// The budget's currency, when the budget is known.
fn budget_currency(session: &Session, entity_id: &str) -> Option<String> {
	session
		.budget_entity(entity_id)
		.map(|entity| entity.base_currency_code)
}

pub(super) fn page(ctx: &Context, account: &Account) -> Element {
	let Some(account_id) = account.id.clone() else {
		return calm::empty("This account is unavailable.", None);
	};
	let key = (
		ctx.session.generation(),
		ctx.route.entity_id.as_str(),
		account_id.as_str(),
		"wallet",
	);
	let state = State {
		loaded: remember_keyed(&key, Loaded::default),
		read: remember_keyed(&key, Read::default),
		stop: remember_keyed(&key, Stop::default),
		full_address: remember_keyed(&key, || false),
		show_hidden: remember_keyed(&key, || false),
		verdict: remember_keyed(&key, Verdict::default),
		revision: remember_keyed(&(key, "wallet-revision"), || 0_u64),
	};
	remember_keyed(&key, || {
		load(ctx, account, state);
		true
	});
	let body = match state.loaded.get() {
		Loaded::Loading => calm::status("Reading this wallet…"),
		Loaded::Failed(failure) => {
			let retry = ctx.clone();
			let account = account.clone();
			View()
				.class("flex-row flex-wrap items-center gap-x-3")
				.child(Alert(load_failure(failure)).class("min-w-0 shrink text-base"))
				.child(focus_drawn(
					calm::action("Try again")
						.class("relative")
						.on_press(move || load(&retry, &account, state)),
					InkShape::Rectangle,
					201,
					"wallet-try-again",
				))
		}
		Loaded::Unwatched => {
			calm::empty(
				"This account isn't watching a wallet any more, so there's nothing to read.",
				None,
			)
		}
		Loaded::Ready(shown) => ready(ctx, account, &shown, state),
	};
	let nav = ctx.navigation.clone();
	let parent = Accounts::new(&ctx.route.entity_id);
	let picker_nav = ctx.navigation.clone();
	let picker = ctx.route.clone().with_sheet("accounts");
	let header = View()
		.class("gap-2")
		.child(focus_drawn(
			Pressable("Back to accounts")
				.class(
					"relative min-h-11 self-start flex-row items-center gap-1 min-[900px]:hidden",
				)
				.child(Icon::Left.draw("size-4", BALLPOINT))
				.child(Text("Accounts").class(BODY))
				.on_press(move || crate::navigation::return_to(&nav, parent.clone())),
			InkShape::Rectangle,
			202,
			"wallet-back",
		))
		.child(
			View()
				.class("min-w-0 flex-row flex-wrap items-center gap-2")
				.child(calm::title_in(&account.name, crate::theme::MINT))
				.child(
					View()
						.class("shrink-0 flex-row items-center gap-1 rounded-md px-2 py-1")
						.class(crate::theme::BG_MIST_2)
						.child(Icon::Wallet.draw("size-4", INK_2))
						.child(Text("Watched wallet").class("text-[0.8125rem] font-bold")),
				)
				.child(focus_drawn(
					ledger_layout::icon_button("Choose account", Icon::Down)
						.class("relative hidden min-[900px]:flex")
						.on_press(move || picker_nav.navigate(picker.clone())),
					InkShape::Ellipse,
					203,
					"wallet-choose-account",
				)),
		);
	let mut page = View()
		.test_id("wallet-account")
		.class("min-h-0 min-w-0 flex-1")
		.child(
			ScrollView().class("min-h-0 flex-1").child(
				View()
					.class("w-full max-w-2xl gap-4 px-4 py-3 min-[600px]:px-6")
					.child(header)
					.child(body),
			),
		);
	if ctx.route.sheet.as_deref() == Some(STOP_SHEET)
		&& let Loaded::Ready(shown) = state.loaded.get()
	{
		page = page.child(stop_sheet(ctx, account, &shown.wallet, state));
	}
	if ctx.route.sheet.as_deref() == Some(settings::SHEET)
		&& let Loaded::Ready(shown) = state.loaded.get()
	{
		page = page.child(settings::sheet(
			ctx,
			account,
			&shown.wallet,
			&shown.holdings,
			state,
		));
	}
	page
}

fn load_failure(failure: Failure) -> String {
	match failure {
		Failure::Offline => {
			"You're offline, so this wallet can't be shown. Try again once you're connected.".into()
		}
		_ => "This wallet couldn't be loaded just now. Nothing about it has changed.".into(),
	}
}

/// Reads the wallet, its holdings and the rate to the budget's currency.
fn load(ctx: &Context, account: &Account, state: State) {
	state.loaded.set(Loaded::Loading);
	let session = ctx.session.clone();
	let account = account.clone();
	let entity_id = ctx.route.entity_id.clone();
	tasks::spawn(async move {
		let loaded = match fetch(&session, &account, &entity_id).await {
			Ok(loaded) => loaded,
			Err(error) => {
				match failure(&error) {
					Some(failure) => Loaded::Failed(failure),
					None => return,
				}
			}
		};
		if state.loaded.try_get_untracked().is_some() {
			state.loaded.set(loaded);
		}
	});
}

/// Reads the wallet again after a change, keeping the page mounted, and
/// has the parts read on their own read again too.
fn refresh(ctx: &Context, account: &Account, state: State) {
	let session = ctx.session.clone();
	let accounts = ctx.accounts;
	let entity_id = ctx.route.entity_id.clone();
	let account = account.clone();
	tasks::spawn(async move {
		accounts.refresh(&session, &entity_id);
		if let Ok(loaded) = fetch(&session, &account, &entity_id).await
			&& state.loaded.try_get_untracked().is_some()
		{
			state.loaded.set(loaded);
			state
				.revision
				.update(|revision| *revision = revision.wrapping_add(1));
		}
	});
}

async fn fetch(
	session: &Session,
	account: &Account,
	entity_id: &str,
) -> Result<Loaded, SessionError> {
	let entity = budget(session, entity_id).await?;
	let account_id = account.id.clone().unwrap_or_default();
	let wallet = session
		.request(|client, token| {
			let account_id = account_id.clone();
			async move { client.wallet_for_account(&token, &account_id).await }
		})
		.await?;
	let Some(wallet) = wallet else {
		return Ok(Loaded::Unwatched);
	};
	let holdings = holdings(session, &wallet).await?;
	let rate = rate(
		session,
		&account.currency_code,
		Some(&entity.base_currency_code),
		&entity.time_zone,
	)
	.await;
	Ok(Loaded::Ready(Box::new(Shown {
		wallet,
		holdings,
		rate,
	})))
}

/// The budget this wallet belongs to, read once when this session hasn't
/// seen it yet (a wallet opened straight from its address).
async fn budget(session: &Session, entity_id: &str) -> Result<Entity, SessionError> {
	if let Some(entity) = session.budget_entity(entity_id) {
		return Ok(entity);
	}
	let entity = session
		.request(|client, token| {
			let entity_id = entity_id.to_owned();
			async move { client.entity(&token, &entity_id).await }
		})
		.await?;
	session.remember_entities([entity.clone()]);
	Ok(entity)
}

async fn holdings(session: &Session, wallet: &Wallet) -> Result<Vec<WalletHolding>, SessionError> {
	let wallet_id = wallet.id.clone().unwrap_or_default();
	session
		.request(|client, token| {
			let wallet_id = wallet_id.clone();
			async move { client.list_wallet_holdings(&token, &wallet_id).await }
		})
		.await
}

/// The rate from the wallet's currency to the budget's, for today. A rate
/// that can't be had leaves the value in its own currency, said so.
async fn rate(session: &Session, from: &str, to: Option<&str>, zone: &str) -> Rate {
	let Some(to) = to.filter(|to| *to != from) else {
		return Rate::Same;
	};
	let Some(today) = crate::services::entity_today(zone) else {
		return Rate::Missing;
	};
	let (from, to, date) = (from.to_owned(), to.to_owned(), table::wire_day(today));
	match session
		.request(|client, token| {
			let (from, to, date) = (from.clone(), to.clone(), date.clone());
			async move { client.fx_quote(&token, &from, &to, &date).await }
		})
		.await
	{
		Ok(quote) => Rate::Quoted(quote),
		Err(_) => Rate::Missing,
	}
}

/// The figure when nothing held has a price: a zero would read as "empty".
const UNPRICED: &str = "No price yet";

/// What the figure says: the total, in the budget's currency when a rate
/// allows, and how it got there.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Worth {
	pub(super) figure: String,
	/// How the figure was reached, when it was converted or could not be.
	pub(super) note: Option<String>,
}

fn visible(holding: &WalletHolding) -> bool {
	matches!(
		holding.spam_verdict,
		SpamVerdict::Clean | SpamVerdict::AllowedByUser
	)
}

/// The value of the holdings that carry a price in `currency`.
fn total(holdings: &[WalletHolding], currency: &str) -> Option<i64> {
	let priced: Vec<i64> = holdings
		.iter()
		.filter(|holding| visible(holding))
		.filter(|holding| holding.price_currency_code.as_deref() == Some(currency))
		.filter_map(|holding| holding.value_minor)
		.collect();
	(!priced.is_empty()).then(|| priced.into_iter().fold(0, i64::saturating_add))
}

fn worth(holdings: &[WalletHolding], currency: &str, budget: Option<&str>, rate: &Rate) -> Worth {
	let Some(total) = total(holdings, currency) else {
		// An empty wallet is worth nothing; holdings without a price aren't.
		if !holdings.iter().any(visible) {
			return Worth {
				figure: budget_amount(0, budget.unwrap_or(currency)),
				note: None,
			};
		}
		return Worth {
			figure: UNPRICED.to_owned(),
			note: Some("Nothing here has a price yet, so it isn't counted.".to_owned()),
		};
	};
	let own = named_amount(total, currency);
	match (rate, budget) {
		(Rate::Quoted(quote), Some(budget)) => {
			match convert_minor_units(
				total,
				&quote.rate,
				currency_decimals_for_code(currency),
				currency_decimals_for_code(budget),
			) {
				Some(converted) => {
					let day = crate::components::calm_forms::display_date(&quote.rate_date);
					let mut note = format!("Converted from {own} at the {day} rate.");
					if quote.is_stale {
						note.push_str(" That rate is old.");
					}
					Worth {
						figure: budget_amount(converted, budget),
						note: Some(note),
					}
				}
				None => missing_rate(own, currency, budget),
			}
		}
		(Rate::Missing, Some(budget)) => missing_rate(own, currency, budget),
		_ => {
			Worth {
				figure: own,
				note: None,
			}
		}
	}
}

fn missing_rate(own: String, currency: &str, budget: &str) -> Worth {
	Worth {
		figure: own,
		note: Some(format!(
			"Shown in {currency}: there's no {currency} to {budget} rate yet."
		)),
	}
}

/// How long ago `at` was, as a sentence ends: "just now", "5 minutes ago",
/// "on 2 Dec 2026". `None` for a time that can't be read.
pub(super) fn ago(at: &str, now_ms: i64) -> Option<String> {
	let at = chrono::DateTime::parse_from_rfc3339(at)
		.ok()?
		.with_timezone(&chrono::Utc);
	let seconds = (now_ms - at.timestamp_millis()) / 1000;
	let count = |n: i64, unit: &str| {
		if n == 1 {
			format!("1 {unit} ago")
		} else {
			format!("{n} {unit}s ago")
		}
	};
	Some(match seconds {
		..60 => "just now".to_owned(),
		60..3_600 => count(seconds / 60, "minute"),
		3_600..86_400 => count(seconds / 3_600, "hour"),
		86_400..604_800 => count(seconds / 86_400, "day"),
		_ => format!(
			"on {}",
			crate::components::calendar::date_label(at.date_naive())
		),
	})
}

fn now_ms() -> i64 {
	crate::services::current_unix_ms().unwrap_or(0)
}

/// When the wallet was last read, in a few words.
fn last_read(wallet: &Wallet, now: i64) -> String {
	let when = wallet.last_synced_at.as_deref().and_then(|at| ago(at, now));
	match (wallet.sync_status, when) {
		(SyncStatus::Failed, Some(when)) => {
			format!(
				"The last read didn't finish. These figures are from {}.",
				when.trim_start_matches("on ")
			)
		}
		(SyncStatus::Failed, None) => {
			"This wallet couldn't be read yet. Try Read again.".to_owned()
		}
		(_, Some(when)) => format!("Read {when}."),
		(_, None) => "Not read yet.".to_owned(),
	}
}

/// A holding's quantity in its own units, from its base units: "0.5",
/// "1,204.125". More than eight decimal places are cut, and the amount says
/// it is approximate.
pub(super) fn quantity(raw: &str, decimals: u32) -> String {
	let digits = raw.trim_start_matches('0');
	if !raw.bytes().all(|byte| byte.is_ascii_digit()) || raw.is_empty() {
		return "an unknown amount of".to_owned();
	}
	let decimals = decimals as usize;
	let padded = format!("{digits:0>width$}", width = decimals + 1);
	let (whole, fraction) = padded.split_at(padded.len() - decimals);
	let shown = &fraction[..fraction.len().min(8)];
	let cut = fraction[shown.len()..].bytes().any(|byte| byte != b'0');
	let shown = shown.trim_end_matches('0');
	let mut grouped = String::new();
	for (index, character) in whole.chars().enumerate() {
		if index > 0 && (whole.len() - index) % 3 == 0 {
			grouped.push(',');
		}
		grouped.push(character);
	}
	if cut && grouped == "0" && shown.is_empty() {
		return "less than 0.00000001".to_owned();
	}
	let number = if shown.is_empty() {
		grouped
	} else {
		format!("{grouped}.{shown}")
	};
	if cut {
		format!("about {number}")
	} else {
		number
	}
}

/// What a holding's price says about itself: missing, or old.
pub(super) fn price_marker(holding: &WalletHolding, now: i64) -> Option<String> {
	if holding.value_minor.is_none() || holding.price_quality == PriceQuality::Unpriced {
		return Some("No price, so not counted".into());
	}
	let at = holding.price_as_of.as_deref();
	let age = at
		.and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
		.map(|at| now - at.timestamp_millis());
	let old = holding.price_quality == PriceQuality::Cached
		|| age.is_some_and(|age| age > STALE_PRICE_MS);
	if !old {
		return None;
	}
	Some(match at.and_then(|at| ago(at, now)) {
		Some(when) => format!("Older price, from {}", when.trim_start_matches("on ")),
		None => "Older price".to_owned(),
	})
}

fn holding_row(holding: &WalletHolding, now: i64, action: Option<Element>) -> Element {
	let name = holding
		.name
		.clone()
		.or_else(|| holding.symbol.clone())
		.unwrap_or_else(|| "Unknown asset".to_owned());
	let mut amount =
		openbudget_money::present_quantity(quantity(&holding.quantity_raw, holding.decimals), None);
	if let Some(symbol) = &holding.symbol {
		amount = format!("{amount} {symbol}");
	}
	match holding.position {
		HoldingPosition::Available => {}
		HoldingPosition::Staked => amount.push_str(" · staked"),
		HoldingPosition::UnclaimedRewards => amount.push_str(" · rewards to claim"),
	}
	let value = match (holding.value_minor, &holding.price_currency_code) {
		(Some(minor), Some(code)) if holding.price_quality != PriceQuality::Unpriced => {
			Some(named_amount(minor, code))
		}
		_ => None,
	};
	let marker = price_marker(holding, now);
	let pnl = unrealised(holding);
	let phrase = [
		Some(name.clone()),
		Some(amount.clone()),
		value.clone(),
		pnl.clone(),
		marker.clone(),
	]
	.into_iter()
	.flatten()
	.collect::<Vec<_>>()
	.join(", ");
	let row =
		View()
			.role(Role::ListItem)
			.class("relative min-h-14 flex-row items-center justify-between gap-3 py-2")
			.child(calm::row_rule(calm::Rule::Light))
			.child(
				View()
					.class("min-w-0 flex-1 gap-0.5")
					.child(Text(name).class("truncate text-base font-semibold"))
					.child(
						View()
							.class("flex-row flex-wrap items-center gap-x-2")
							.child(
								Text(amount)
									.class(FIGURES)
									.class("text-sm")
									.class(crate::theme::TEXT_INK_2),
							)
							.children(pnl.clone().map(|pnl| {
								Text(pnl).class("text-sm").class(crate::theme::TEXT_INK_2)
							})),
					),
			)
			.child(
				View()
					.class("shrink-0 items-end gap-0.5")
					.child(
						Text(value.clone().unwrap_or_else(|| "No price".to_owned()))
							.class(FIGURES)
							.class("text-base")
							.class(tone_class(
								"text",
								if value.is_some() { INK } else { INK_3 },
							)),
					)
					.children(marker.map(|marker| {
						View()
							.class("flex-row items-center gap-1")
							.child(Icon::Alert.draw("size-3.5", NEEDS_MONEY_PEN))
							.child(
								Text(marker)
									.class("text-[0.8125rem]")
									.class(crate::theme::TEXT_INK_3),
							)
					})),
			);
	let row = calm::spoken(row, phrase);
	match action {
		// The action sits beside the spoken row, so it keeps its own name.
		Some(action) => {
			View()
				.class("flex-row items-center gap-2")
				.child(View().class("min-w-0 flex-1").child(row))
				.child(action)
		}
		None => row,
	}
}

/// How a holding's value stands against what it cost, in its own price
/// currency: "Up USD $5.00 on what it cost". Nothing when there is no value
/// or no cost to compare: a "Cost unknown" on every row of a wallet the
/// reader has no history for would crowd out the price markers.
pub(super) fn unrealised(holding: &WalletHolding) -> Option<String> {
	let code = holding.price_currency_code.as_deref()?;
	let value = holding
		.value_minor
		.filter(|_| holding.price_quality != PriceQuality::Unpriced)?;
	let cost = holding.cost_basis_minor?;
	let difference = value.saturating_sub(cost);
	let amount = named_amount(
		i64::try_from(difference.unsigned_abs()).unwrap_or(i64::MAX),
		code,
	);
	Some(match difference.signum() {
		1 => En.wallet_holding_up(&amount),
		-1 => En.wallet_holding_down(&amount),
		_ => En.wallet_holding_level().to_owned(),
	})
}

/// The name a holding is shown and spoken by.
fn holding_name(holding: &WalletHolding) -> String {
	holding
		.name
		.clone()
		.or_else(|| holding.symbol.clone())
		.unwrap_or_else(|| "Unknown asset".to_owned())
}

/// Hide or Count it for one holding: the person's own call on whether it
/// counts toward the wallet's value.
fn verdict_action(
	ctx: &Context,
	account: &Account,
	holding: &WalletHolding,
	verdict: HoldingVerdict,
	state: State,
) -> Option<Element> {
	let holding_id = holding.id.clone()?;
	let name = holding_name(holding);
	let (label, spoken) = match verdict {
		HoldingVerdict::HiddenByUser => {
			(
				En.wallet_holding_hide(),
				En.wallet_holding_hide_label(&name),
			)
		}
		_ => {
			(
				En.wallet_holding_count(),
				En.wallet_holding_count_label(&name),
			)
		}
	};
	let saving = state.verdict.get() == Verdict::Saving;
	let ctx = ctx.clone();
	let account = account.clone();
	Some(
		Pressable(spoken)
			.class(BODY)
			.class("min-h-11 min-w-11 shrink-0 justify-center rounded-lg px-2")
			.class(HOVER_BG_MIST)
			.unavailable(saving.then(|| En.wallet_verdict_saving()))
			.child(
				Text(label)
					.aria_hidden(true)
					.class("text-sm font-semibold")
					.class(TEXT_BALLPOINT),
			)
			.on_press(move || set_verdict(&ctx, &account, &holding_id, verdict, state)),
	)
}

/// Saves the person's call on a holding, then shows the wallet again with
/// the value the server worked out.
fn set_verdict(
	ctx: &Context,
	account: &Account,
	holding_id: &str,
	verdict: HoldingVerdict,
	state: State,
) {
	state.verdict.set(Verdict::Saving);
	let session = ctx.session.clone();
	let accounts = ctx.accounts;
	let entity_id = ctx.route.entity_id.clone();
	let account = account.clone();
	let holding_id = holding_id.to_owned();
	tasks::spawn(async move {
		let result = session
			.request(|client, token| {
				let holding_id = holding_id.clone();
				async move {
					client
						.set_wallet_holding_verdict(&token, &holding_id, verdict)
						.await
				}
			})
			.await;
		let next = match result {
			Ok(_) => {
				accounts.refresh(&session, &entity_id);
				if let Ok(loaded) = fetch(&session, &account, &entity_id).await
					&& state.loaded.try_get_untracked().is_some()
				{
					state.loaded.set(loaded);
				}
				Verdict::Idle
			}
			Err(error) => {
				match failure(&error) {
					Some(failure) => Verdict::Failed(failure),
					None => return,
				}
			}
		};
		if state.verdict.try_get_untracked().is_some() {
			state.verdict.set(next);
		}
	});
}

fn ready(ctx: &Context, account: &Account, shown: &Shown, state: State) -> Element {
	let now = now_ms();
	let budget = budget_currency(&ctx.session, &ctx.route.entity_id);
	let worth = worth(
		&shown.holdings,
		&account.currency_code,
		budget.as_deref(),
		&shown.rate,
	);
	let network = network_name(shown.wallet.network);
	let address = shown.wallet.address.clone();
	let full = state.full_address.get();
	let toggle = state.full_address;
	let address_row = View()
		.class("flex-row flex-wrap items-center gap-x-2")
		.child(
			Text(network.to_owned())
				.class("text-sm font-semibold")
				.class(crate::theme::TEXT_INK_2),
		)
		.child(focus_drawn(
			Pressable(if full {
				format!("Address {address}, show it shortened")
			} else {
				format!("Address {}, show it in full", short(&address))
			})
			.test_id("wallet-address")
			.class("relative min-h-11 min-w-0 shrink justify-center rounded-md px-1")
			.class(crate::theme::HOVER_BG_MIST)
			.child(
				Text(if full {
					breakable(&address)
				} else {
					short(&address)
				})
				.aria_hidden(true)
				.class(FIGURES)
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
			)
			.on_press(move || toggle.update(|full| *full = !*full)),
			InkShape::Rectangle,
			204,
			"wallet-address",
		))
		.children(copy_button(&address));
	let reading = state.read.get();
	let read_ctx = ctx.clone();
	let read_account = account.clone();
	let wallet = shown.wallet.clone();
	let read_again = focus_drawn(
		ledger_layout::quiet_action("Read again", Icon::Refresh)
			.test_id("wallet-read-again")
			.class("relative")
			.unavailable((reading == Read::Reading).then_some("Reading this wallet now."))
			.on_press(move || read_again(&read_ctx, &read_account, &wallet, state)),
		InkShape::Rectangle,
		206,
		"wallet-read-again",
	);
	let settings_focus = FocusRequest::new();
	let settings_ctx = ctx.clone();
	let settings_wallet = shown.wallet.clone();
	let settings = focus_drawn(
		ledger_layout::icon_button(En.wallet_settings_open(), Icon::Settings)
			.test_id("wallet-settings-open")
			.class("relative")
			.focus_on(settings_focus)
			.on_press(move || settings::open(&settings_ctx, &settings_wallet, settings_focus)),
		InkShape::Ellipse,
		211,
		"wallet-settings-open",
	);
	let stop_focus = FocusRequest::new();
	let stop_ctx = ctx.clone();
	let stop_route = ctx.route.clone().with_sheet(STOP_SHEET);
	let stop = focus_drawn(
		ledger_layout::quiet_action("Stop watching", Icon::Close)
			.class("relative")
			.focus_on(stop_focus)
			.on_press(move || {
				stop_ctx.open_sheet(stop_route.clone(), stop_focus);
			}),
		InkShape::Rectangle,
		207,
		"wallet-stop-watching",
	);
	let read_line = match reading {
		Read::Idle => None,
		Read::Reading => Some(calm::status("Reading this wallet…")),
		Read::Done(message) => Some(Status(message).class("text-base")),
		Read::Failed(failure) => {
			Some(
				Alert(match failure {
					Failure::Offline => {
						"You're offline, so the wallet wasn't read. These figures are from the last read."
					}
					_ => {
						"This wallet couldn't be read just now. These figures are from the last read."
					}
				})
				.class("text-base")
				.class(crate::theme::TEXT_OVERSPENT_PEN),
			)
		}
	};
	let visible: Vec<&WalletHolding> = shown
		.holdings
		.iter()
		.filter(|holding| visible(holding))
		.collect();
	let hidden_holdings: Vec<&WalletHolding> = shown
		.holdings
		.iter()
		.filter(|holding| !self::visible(holding))
		.collect();
	let hidden_by_you = hidden_holdings
		.iter()
		.filter(|holding| holding.spam_verdict == SpamVerdict::HiddenByUser)
		.count();
	// The spam sentence counts only what the automatic check hid.
	let hidden = hidden_holdings.len() - hidden_by_you;
	let list = if visible.is_empty() {
		calm::empty("This wallet holds nothing right now.", None)
	} else {
		View()
			.role(Role::List)
			.aria_label("Holdings")
			.test_id("wallet-holdings")
			.children(visible.iter().map(|holding| {
				let hide =
					verdict_action(ctx, account, holding, HoldingVerdict::HiddenByUser, state);
				holding_row(holding, now, hide)
			}))
	};
	let show_hidden = state.show_hidden.get();
	let hidden_toggle = (!hidden_holdings.is_empty()).then(|| {
		let toggle = state.show_hidden;
		calm::action(if show_hidden {
			En.wallet_hide_hidden()
		} else {
			En.wallet_show_hidden()
		})
		.test_id("wallet-show-hidden")
		.class("self-start")
		.on_press(move || toggle.update(|shown| *shown = !*shown))
	});
	let hidden_list = (show_hidden && !hidden_holdings.is_empty()).then(|| {
		View()
			.role(Role::List)
			.aria_label(En.wallet_hidden_holdings())
			.test_id("wallet-hidden-holdings")
			.children(hidden_holdings.iter().map(|holding| {
				let count =
					verdict_action(ctx, account, holding, HoldingVerdict::AllowedByUser, state);
				holding_row(holding, now, count)
			}))
	});
	let wallet_id = shown.wallet.id.clone().unwrap_or_default();
	let revision = state.revision.get();
	// A wallet on one network already says how its last read went above;
	// only one that reads several asks how each one went.
	let network_section = if networks::reading(&shown.wallet).len() > 1 {
		let (states, supported) = networks::load(&ctx.session, &wallet_id, revision);
		match states.get() {
			networks::States::Loading => None,
			networks::States::Failed => networks::section(&[], true, now),
			networks::States::Ready(rows) => {
				let supported = supported.get();
				networks::section(
					&networks::rows(&shown.wallet, &shown.holdings, &rows, supported.as_deref()),
					false,
					now,
				)
			}
		}
	} else {
		None
	};
	let history = history::state(&ctx.session, &wallet_id, revision);
	let verdict_line = match state.verdict.get() {
		Verdict::Failed(Failure::Offline) => Some(En.wallet_verdict_offline()),
		Verdict::Failed(_) => Some(En.wallet_verdict_failed()),
		_ => None,
	}
	.map(|message| {
		Alert(message)
			.class("text-base")
			.class(crate::theme::TEXT_OVERSPENT_PEN)
	});
	View()
		.class("gap-4")
		.child(address_row)
		.child(
			View()
				.test_id("wallet-worth")
				.class("gap-1")
				.child(calm::headline(
					if worth.figure == UNPRICED {
						"Worth"
					} else {
						"Worth about"
					},
					&worth.figure,
				))
				.children(
					worth
						.note
						.map(|note| Text(note).class("text-sm").class(crate::theme::TEXT_INK_2)),
				)
				.child(
					Text(last_read(&shown.wallet, now))
						.test_id("wallet-last-read")
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2),
				),
		)
		.child(
			View()
				.class("flex-row flex-wrap items-center gap-x-3")
				.child(read_again)
				.child(settings)
				.child(stop),
		)
		.children(read_line)
		.children(network_section)
		.child(
			View()
				.class("gap-1")
				.child(calm::section_heading("Holdings"))
				.child(list)
				.children((hidden > 0).then(|| {
					Text(if hidden == 1 {
						"1 more is hidden because it looks like spam.".to_owned()
					} else {
						format!("{hidden} more are hidden because they look like spam.")
					})
					.class("pt-2 text-sm")
					.class(crate::theme::TEXT_INK_3)
				}))
				.children((hidden_by_you > 0).then(|| {
					Text(En.wallet_hidden_by_you(&hidden_by_you.to_string()))
						.test_id("wallet-hidden-by-you")
						.class("text-sm")
						.class(crate::theme::TEXT_INK_3)
				}))
				.children(hidden_toggle)
				.children(hidden_list)
				.children(verdict_line),
		)
		.child(
			Text(READ_ONLY)
				.test_id("wallet-read-only")
				.class("text-sm")
				.class(crate::theme::TEXT_INK_3),
		)
		.child(history::transactions_section(
			&ctx.session,
			&wallet_id,
			history,
		))
		.child(history::tax_years_section(
			&ctx.session,
			&wallet_id,
			&ctx.route.entity_id,
			history,
		))
}

fn network_name(network: WalletNetwork) -> &'static str {
	match network {
		WalletNetwork::SolanaMainnet | WalletNetwork::SolanaDevnet => "Solana",
		WalletNetwork::BitcoinMainnet => "Bitcoin",
		WalletNetwork::XrplMainnet => "XRP Ledger",
		WalletNetwork::TronMainnet => "Tron",
		WalletNetwork::EthereumMainnet
		| WalletNetwork::BaseMainnet
		| WalletNetwork::ArbitrumOne
		| WalletNetwork::OpMainnet
		| WalletNetwork::PolygonPos
		| WalletNetwork::BnbSmartChain
		| WalletNetwork::AvalancheCChain => "Ethereum",
		WalletNetwork::Hyperliquid => "Hyperliquid",
		WalletNetwork::DogecoinMainnet => "Dogecoin",
		WalletNetwork::LitecoinMainnet => "Litecoin",
		WalletNetwork::CardanoMainnet => "Cardano",
		WalletNetwork::TonMainnet => "TON",
		WalletNetwork::SuiMainnet => "Sui",
		WalletNetwork::AptosMainnet => "Aptos",
		WalletNetwork::Unknown => "Blockchain",
	}
}

/// Copies the whole address, where the host gives the app a clipboard.
fn copy_button(address: &str) -> Option<Element> {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	{
		let address = address.to_owned();
		Some(focus_drawn(
			ledger_layout::icon_button("Copy the full address", Icon::Copy)
				.class("relative")
				.on_press(move || crate::components::intake::copy_text(&address)),
			InkShape::Ellipse,
			205,
			"wallet-copy",
		))
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	{
		let _ = address;
		None
	}
}

/// What one read did, in a sentence.
pub(super) fn read_sentence(result: &WalletSyncResult) -> String {
	if result.read_networks.is_empty() && result.failed_networks.is_empty() {
		return "It was read in the last 5 minutes, so these figures are already current.".into();
	}
	if !result.failed_networks.is_empty() {
		return "Read again, but some networks didn't answer, so part of this is from before."
			.into();
	}
	"Read again just now.".into()
}

fn read_again(ctx: &Context, account: &Account, wallet: &Wallet, state: State) {
	let Some(wallet_id) = wallet.id.clone() else {
		return;
	};
	state.read.set(Read::Reading);
	let session = ctx.session.clone();
	let accounts = ctx.accounts;
	let entity_id = ctx.route.entity_id.clone();
	let account = account.clone();
	tasks::spawn(async move {
		let result = session
			.request(|client, token| {
				let wallet_id = wallet_id.clone();
				async move { client.sync_wallet(&token, &wallet_id).await }
			})
			.await;
		let read = match result {
			Ok(result) => {
				// Keep the wallet mounted while its sidebar balance refreshes.
				// A loading screen would discard the in-flight read status.
				accounts.refresh(&session, &entity_id);
				if let Ok(loaded) = fetch(&session, &account, &entity_id).await
					&& state.loaded.try_get_untracked().is_some()
				{
					state.loaded.set(loaded);
					state
						.revision
						.update(|revision| *revision = revision.wrapping_add(1));
				}
				Read::Done(read_sentence(&result))
			}
			Err(error) => {
				match failure(&error) {
					Some(failure) => Read::Failed(failure),
					None => return,
				}
			}
		};
		if state.read.try_get_untracked().is_some() {
			state.read.set(read);
		}
	});
}

fn stop_sheet(ctx: &Context, account: &Account, wallet: &Wallet, state: State) -> Element {
	let stop = state.stop.get();
	let busy = stop == Stop::Stopping;
	let close = ctx.clone();
	let keep = ctx.clone();
	let flow = ctx.clone();
	let wallet_id = wallet.id.clone();
	let name = account.name.clone();
	let body = View()
		.class("gap-3")
		.child(
			View()
				.class("flex-row items-center justify-between gap-2")
				.child(
					Heading(2, "Stop watching this wallet?")
						.class(DISPLAY)
						.class("min-w-0 flex-1 text-xl"),
				)
				.child(focus_drawn(
					ledger_layout::icon_button("Close", Icon::Close)
						.class("relative")
						.unavailable(busy.then_some("Stopping now."))
						.on_press(move || close.close_sheet()),
					InkShape::Ellipse,
					208,
					"wallet-stop-close",
				)),
		)
		.child(Text(format!(
			"OpenBudget will stop reading {} and remove the {} account, with its holdings and the values it recorded.",
			short(&wallet.address),
			account.name
		)))
		.child(
			Text("Nothing happens to the wallet itself, and your budget doesn't change.")
				.class(crate::theme::TEXT_INK_2),
		)
		.children(match stop {
			Stop::Failed(failure) => {
				Some(
					Alert(match failure {
						Failure::Offline => "You're offline, so the wallet is still watched. Try again once you're connected.",
						_ => "OpenBudget couldn't stop watching just now. The wallet is still watched. Try again.",
					})
					.class("text-base")
					.class(crate::theme::TEXT_OVERSPENT_PEN),
				)
			}
			_ => None,
		});
	let keep_flow = ctx.clone();
	let keep_wallet_id = wallet.id.clone();
	let keep_name = account.name.clone();
	let primary = SketchPrimary(if busy { "Stopping…" } else { "Stop watching" })
		.test_id("wallet-stop")
		.unavailable(busy.then_some("Stopping now."))
		.on_press(move || {
			if let Some(wallet_id) = wallet_id.clone() {
				stop_watching(&flow, &wallet_id, &name, true, state);
			}
		});
	// The earlier app's disconnect kept the account and its history: that
	// stays possible here, as the quieter choice.
	let keep_account = View()
		.class("gap-1")
		.child(
			Text(En.wallet_stop_keep_account_hint(&account.name))
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		)
		.child(
			calm::action(En.wallet_stop_keep_account())
				.test_id("wallet-stop-keep-account")
				.class("self-start")
				.unavailable(busy.then_some("Stopping now."))
				.on_press(move || {
					if let Some(wallet_id) = keep_wallet_id.clone() {
						stop_watching(&keep_flow, &wallet_id, &keep_name, false, state);
					}
				}),
		);
	let footer = View()
		.class("gap-1")
		.child(primary)
		.child(keep_account)
		.child(focus_drawn(
			calm::action("Keep watching")
				.class("relative")
				.unavailable(busy.then_some("Stopping now."))
				.on_press(move || keep.close_sheet()),
			InkShape::Rectangle,
			209,
			"wallet-keep-watching",
		));
	let closing = ctx.clone();
	ledger_layout::sheet(
		"Stop watching this wallet?",
		"wallet-stop-sheet",
		ledger_layout::Form::Dialog,
		ledger_layout::Parts::titled(body).footer(footer),
		move || closing.close_sheet(),
	)
}

/// Stops watching the wallet. With `delete_account` its account goes too;
/// without it the account stays with the values it recorded.
fn stop_watching(ctx: &Context, wallet_id: &str, name: &str, delete_account: bool, state: State) {
	let route = ctx.route.clone();
	state.stop.set(Stop::Stopping);
	let session = ctx.session.clone();
	let navigation = ctx.navigation.clone();
	let accounts = ctx.accounts;
	let memory = ctx.memory.clone();
	let entity_id = ctx.route.entity_id.clone();
	let generation = session.generation();
	let (wallet_id, name) = (wallet_id.to_owned(), name.to_owned());
	tasks::spawn(async move {
		let result = session
			.request_once(generation, |client, token| {
				let wallet_id = wallet_id.clone();
				async move {
					client
						.disconnect_wallet(&token, &wallet_id, delete_account)
						.await
				}
			})
			.await;
		match result {
			Ok(()) => {
				if delete_account {
					memory.update(|state| state.announce(format!("Stopped watching {name}.")));
					accounts.load(&session, &navigation, &entity_id);
					navigation.replace(Accounts::new(&entity_id));
					return;
				}
				memory.update(|state| state.announce(En.wallet_stopped_kept(&name)));
				accounts.load(&session, &navigation, &entity_id);
				if state.loaded.try_get_untracked().is_some() {
					state.loaded.set(Loaded::Unwatched);
					state.stop.set(Stop::Asking);
				}
				navigation.replace(Accounts {
					sheet: None,
					..route
				});
			}
			Err(error) => {
				if let Some(failure) = failure(&error)
					&& state.stop.try_get_untracked().is_some()
				{
					state.stop.set(Stop::Failed(failure));
				}
			}
		}
	});
}

#[cfg(test)]
mod tests {
	use super::*;

	const NOW: &str = "2026-12-03T12:00:00Z";

	fn now() -> i64 {
		chrono::DateTime::parse_from_rfc3339(NOW)
			.unwrap()
			.timestamp_millis()
	}

	fn holding(value: Option<i64>, quality: PriceQuality, as_of: Option<&str>) -> WalletHolding {
		WalletHolding {
			id: Some("h".into()),
			wallet_id: "w".into(),
			network: WalletNetwork::BitcoinMainnet,
			asset_id: "native".into(),
			position: HoldingPosition::Available,
			symbol: Some("BTC".into()),
			name: Some("Bitcoin".into()),
			decimals: 8,
			quantity_raw: "5000000000".into(),
			is_nft: false,
			spam_verdict: SpamVerdict::Clean,
			price_currency_code: value.map(|_| "USD".into()),
			value_minor: value,
			price_quality: quality,
			price_as_of: as_of.map(Into::into),
			unit_price: None,
			price_source: None,
			cost_basis_minor: None,
			realized_pnl_minor: None,
			metadata_json: None,
		}
	}

	fn quote(rate: &str, stale: bool) -> Rate {
		Rate::Quoted(FxQuoteView {
			from_currency_code: "USD".into(),
			to_currency_code: "GBP".into(),
			rate: rate.into(),
			rate_date: "2026-12-02T00:00:00.000Z".into(),
			source: "market".into(),
			is_stale: stale,
		})
	}

	#[test]
	fn quantities_keep_every_digit_up_to_eight_places() {
		assert_eq!(quantity("5000000000", 8), "50");
		assert_eq!(quantity("123456789", 8), "1.23456789");
		assert_eq!(quantity("1500000", 6), "1.5");
		assert_eq!(quantity("1204125000000000000000", 18), "1,204.125");
		assert_eq!(quantity("0", 8), "0");
		assert_eq!(quantity("1", 0), "1");
		assert_eq!(quantity("1234567", 0), "1,234,567");
		// Wei past eight places are cut, and said to be.
		assert_eq!(quantity("1000000000000000001", 18), "about 1");
		assert_eq!(quantity("123456789123", 18), "about 0.00000012");
		assert_eq!(quantity("123456789", 18), "less than 0.00000001");
		assert_eq!(quantity("12x", 2), "an unknown amount of");
	}

	#[test]
	fn the_figure_says_when_it_was_converted_and_when_it_could_not_be() {
		let holdings = [
			holding(Some(100_000), PriceQuality::Live, Some(NOW)),
			holding(Some(24_000), PriceQuality::Live, Some(NOW)),
			holding(None, PriceQuality::Unpriced, None),
		];
		assert_eq!(
			worth(&holdings, "USD", Some("USD"), &Rate::Same),
			Worth {
				figure: "USD $1,240.00".into(),
				note: None,
			}
		);
		assert_eq!(
			worth(&holdings, "USD", Some("GBP"), &quote("0.8", false)),
			Worth {
				figure: "£992.00".into(),
				note: Some("Converted from USD $1,240.00 at the 2 Dec 2026 rate.".into()),
			}
		);
		assert_eq!(
			worth(&holdings, "USD", Some("GBP"), &quote("0.8", true))
				.note
				.unwrap(),
			"Converted from USD $1,240.00 at the 2 Dec 2026 rate. That rate is old."
		);
		assert_eq!(
			worth(&holdings, "USD", Some("GBP"), &Rate::Missing),
			Worth {
				figure: "USD $1,240.00".into(),
				note: Some("Shown in USD: there's no USD to GBP rate yet.".into()),
			}
		);
		// Nothing priced is not worth nothing: it is said to be uncounted.
		assert_eq!(
			worth(&holdings[2..], "USD", Some("GBP"), &Rate::Missing),
			Worth {
				figure: "No price yet".into(),
				note: Some("Nothing here has a price yet, so it isn't counted.".into()),
			}
		);
		// Spam is never counted.
		let mut spam = holding(Some(9_999_999), PriceQuality::Live, Some(NOW));
		spam.spam_verdict = SpamVerdict::Suspected;
		assert_eq!(
			worth(
				&[holdings[0].clone(), spam],
				"USD",
				Some("USD"),
				&Rate::Same
			)
			.figure,
			"USD $1,000.00"
		);
	}

	#[test]
	fn a_missing_or_old_price_is_marked_and_a_fresh_one_is_not() {
		assert_eq!(
			price_marker(
				&holding(Some(1), PriceQuality::Live, Some("2026-12-03T11:00:00Z")),
				now()
			),
			None
		);
		assert_eq!(
			price_marker(&holding(None, PriceQuality::Unpriced, None), now()).as_deref(),
			Some("No price, so not counted")
		);
		assert_eq!(
			price_marker(
				&holding(Some(1), PriceQuality::Cached, Some("2026-12-03T09:00:00Z")),
				now()
			)
			.as_deref(),
			Some("Older price, from 3 hours ago")
		);
		assert_eq!(
			price_marker(
				&holding(Some(1), PriceQuality::Live, Some("2026-11-30T12:00:00Z")),
				now()
			)
			.as_deref(),
			Some("Older price, from 3 days ago")
		);
		assert_eq!(
			price_marker(
				&holding(Some(1), PriceQuality::Cached, Some("2026-11-01T12:00:00Z")),
				now()
			)
			.as_deref(),
			Some("Older price, from 1 Nov 2026")
		);
	}

	#[test]
	fn ages_read_as_a_sentence_ends() {
		let ago = |at: &str| ago(at, now()).unwrap();
		assert_eq!(ago("2026-12-03T11:59:30Z"), "just now");
		assert_eq!(ago("2026-12-03T11:59:00Z"), "1 minute ago");
		assert_eq!(ago("2026-12-03T11:15:00.000Z"), "45 minutes ago");
		assert_eq!(ago("2026-12-03T10:00:00Z"), "2 hours ago");
		assert_eq!(ago("2026-12-02T11:00:00Z"), "1 day ago");
		assert_eq!(ago("2026-11-01T11:00:00Z"), "on 1 Nov 2026");
		assert_eq!(super::ago("yesterday", now()), None);
	}

	#[test]
	fn a_read_says_what_it_did() {
		let result = |read: Vec<WalletNetwork>, failed: Vec<WalletNetwork>| {
			WalletSyncResult {
				wallet_id: "w".into(),
				inserted_transactions: 0,
				updated_transactions: 0,
				holding_count: 1,
				priced_holding_count: 1,
				unpriced_holding_count: 0,
				read_networks: read,
				failed_networks: failed,
				total_value_minor: Some(1),
				valuation_currency_code: Some("USD".into()),
				synced_at: NOW.into(),
				warnings: Vec::new(),
			}
		};
		assert_eq!(
			read_sentence(&result(vec![WalletNetwork::BitcoinMainnet], vec![])),
			"Read again just now."
		);
		assert_eq!(
			read_sentence(&result(vec![], vec![])),
			"It was read in the last 5 minutes, so these figures are already current."
		);
		assert_eq!(
			read_sentence(&result(
				vec![WalletNetwork::EthereumMainnet],
				vec![WalletNetwork::BaseMainnet]
			)),
			"Read again, but some networks didn't answer, so part of this is from before."
		);
	}
}
