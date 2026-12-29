//! The bank behind an account: when it last updated, how to update it now,
//! and what to do when it cannot.
//!
//! - [`choose`] is the list of banks and the ways each can be connected.
//! - [`monzo`] connects a person's own Monzo.
//! - [`token`] connects banks with a setup token from another company.
//! - [`check`] reconciles an account with what its bank says it holds.
//!
//! Every screen here shares one reading of the budget's bank accounts.

pub(super) mod check;
pub(super) mod choose;
pub(super) mod monzo;
#[cfg(test)]
mod tests;
pub(super) mod token;

use leptoskit::prelude::*;
use openbudget_api::Account;
use openbudget_api::BankFeed;
use openbudget_api::BankFeedState;
use openbudget_api::BankLinkHealth as Health;
use openbudget_api::ServerException;
use openbudget_api::SimplefinConnection;
use openbudget_api::WaitingAnswer;
use openbudget_api::WaitingEntry;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::Context;
use super::table;
use crate::components::balances::budget_amount;
use crate::components::budget_picker::worth::Read;
use crate::components::budget_picker::worth::read;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::calm_forms::display_date;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchButton;
use crate::components::tax::exception;
use crate::remember_keyed;
use crate::routes::Accounts;
use crate::services::foreground;
use crate::services::live;
use crate::services::live::Area;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::theme::TEXT_INK_2;

const MONZO: &str = "monzo";
const SIMPLEFIN: &str = "simplefin";

/// The sheets of this module, as the address names them.
pub(super) const DETAILS: &str = "bank";
pub(super) const CHOOSE: &str = "choose-bank";
pub(super) const CONNECT_MONZO: &str = "monzo";
pub(super) const CONNECT_TOKEN: &str = "bank-token";

#[derive(Clone, Default)]
struct State {
	/// `None` until read.
	feeds: Option<Vec<BankFeed>>,
	/// The connections made with a setup token, once one of them is behind a
	/// bank account or their own sheet has read them.
	tokens: Option<Vec<SimplefinConnection>>,
	busy: bool,
	problem: Option<&'static str>,
	confirm: bool,
}

/// The budget's bank accounts, shared while signed in.
#[derive(Clone, Copy)]
pub(super) struct Banks(RwSignal<State>);

/// What a person asks of a bank account.
#[derive(Clone)]
enum Ask {
	Update,
	Disconnect,
	Attach(String),
	/// As `Attach`, once the person has said yes to it.
	Confirm(String),
	Open,
	/// As `Open`, with the type of account the person says it is.
	OpenAs(String),
	Ignore,
	Join { entry: String, transaction: String },
	Add { entry: String },
	Skip { entry: String },
}

#[cfg(test)]
thread_local! {
	/// The accounts page's own read of bank accounts. Screens tested against
	/// the strict stub server answer each read in turn, so only the tests of
	/// these screens switch it on.
	pub(crate) static TEST_BANK_FEEDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn reads() -> bool {
	#[cfg(test)]
	return TEST_BANK_FEEDS.get();
	#[cfg(not(test))]
	true
}

/// Waits, and says whether it did. Only a screen someone has open can.
async fn pause(milliseconds: u64) -> bool {
	#[cfg(all(target_arch = "wasm32", any(feature = "web", feature = "native")))]
	return live::wait_ms(milliseconds).await;
	#[cfg(not(all(target_arch = "wasm32", any(feature = "web", feature = "native"))))]
	{
		let _ = milliseconds;
		#[cfg(test)]
		tokio::time::sleep(std::time::Duration::from_millis(5)).await;
		cfg!(test)
	}
}

impl Banks {
	fn of(ctx: &Context) -> Self {
		Self(remember_keyed(
			&(ctx.session.generation(), &ctx.route.entity_id, "bank-feeds"),
			State::default,
		))
	}

	/// The bank accounts, read once and again whenever the budget's accounts
	/// have changed or the person comes back to the app. What is shown stays
	/// until the new answer arrives.
	fn current(ctx: &Context) -> Self {
		let banks = Self::of(ctx);
		if reads() {
			let key = (
				ctx.session.generation(),
				&ctx.route.entity_id,
				"bank-feeds-read",
				live::stamp(&ctx.route.entity_id, Area::Accounts),
				foreground::returns_seen(),
			);
			remember_keyed(&key, || {
				banks.load(ctx);
				true
			});
		}
		banks
	}

	fn load(self, ctx: &Context) {
		let (session, entity) = (ctx.session.clone(), ctx.route.entity_id.clone());
		let generation = session.generation();
		tasks::spawn(async move {
			let rows = session
				.request(|client, token| {
					let entity = entity.clone();
					async move {
						let feeds = client.bank_feeds(&token, &entity).await?;
						// What stands in the way of one is only in these.
						let tokens = if feeds.iter().any(|feed| feed.provider == SIMPLEFIN) {
							Some(client.simplefin_connections(&token, &entity).await?)
						} else {
							None
						};
						Ok((feeds, tokens))
					}
				})
				.await;
			if let Ok((feeds, tokens)) = rows
				&& session.generation() == generation
			{
				let _ = self.0.try_update(|state| {
					state.feeds = Some(feeds);
					state.tokens = tokens.or(state.tokens.take());
				});
			}
		});
	}

	fn put(self, feed: BankFeed) {
		let _ = self.0.try_update(|state| {
			let feeds = state.feeds.get_or_insert_default();
			match feeds.iter_mut().find(|f| f.id == feed.id) {
				Some(old) => *old = feed,
				None => feeds.push(feed),
			}
		});
	}

	fn put_token(self, connection: SimplefinConnection) {
		let _ = self.0.try_update(|state| {
			let tokens = state.tokens.get_or_insert_default();
			match tokens.iter_mut().find(|c| c.id == connection.id) {
				Some(old) => *old = connection,
				None => tokens.push(connection),
			}
		});
	}

	/// The bank account that updates `account`.
	fn feed(self, account: &Account) -> Option<BankFeed> {
		let id = account.id.as_deref()?;
		self.0.with(|state| {
			state
				.feeds
				.iter()
				.flatten()
				.find(|feed| feed.account_id.as_deref() == Some(id))
				.cloned()
		})
	}

	fn run(self, ctx: &Context, feed: BankFeed, ask: Ask) {
		if self.0.with_untracked(|state| state.busy) {
			return;
		}
		self.0.update(|state| {
			state.busy = true;
			state.problem = None;
			state.confirm = false;
		});
		let ctx = ctx.clone();
		let generation = ctx.session.generation();
		tasks::spawn(async move {
			let result = request(&ctx, generation, &feed, ask.clone()).await;
			if ctx.session.generation() != generation {
				return;
			}
			let _ = self.0.try_update(|state| {
				state.busy = false;
				state.problem = result.as_ref().err().map(|error| match ask {
					Ask::Disconnect if theirs(error) => En.bank_link_disconnect_theirs(),
					Ask::Update | Ask::Disconnect => En.bank_line_failed(),
					_ => En.bank_link_refused(),
				});
			});
			if let Ok(Some(feed)) = result {
				self.put(feed);
			}
			// One bank account's news can be another's too, and a failure
			// can mean that access has ended.
			self.load(&ctx);
			ctx.accounts.refresh(&ctx.session, &ctx.route.entity_id);
		});
	}
}

/// Whether the server says that a connection is not this person's to end.
fn theirs(error: &SessionError) -> bool {
	exception(error).is_some_and(|said| matches!(said, ServerException::Forbidden))
}

/// Whether the open sheet has a draft that newer figures should wait for.
/// What arrives under a bank's own sheets is mostly what the person has just
/// asked their bank for, and those sheets keep what is typed in them.
pub(super) fn drafting(ctx: &Context) -> bool {
	match ctx.route.sheet.as_deref() {
		None | Some(CHOOSE | CONNECT_MONZO | CONNECT_TOKEN | DETAILS) => false,
		Some("reconcile") => {
			let Some(id) = ctx.route.initial_account_id.as_deref() else {
				return true;
			};
			!Banks::of(ctx).0.with(|state| {
				let mut feeds = state.feeds.iter().flatten();
				feeds.any(|feed| feed.link.is_some() && feed.account_id.as_deref() == Some(id))
			})
		}
		Some(_) => true,
	}
}

async fn request(
	ctx: &Context,
	generation: u64,
	feed: &BankFeed,
	ask: Ask,
) -> Result<Option<BankFeed>, SessionError> {
	let feed = feed.clone();
	ctx.session
		.request_once(generation, |client, token| async move {
			let id = feed.id.as_str();
			Ok(Some(match ask {
				Ask::Update => client.bank_feed_update(&token, id).await?,
				Ask::Disconnect => {
					if let Some(connection) = &feed.connection_id {
						match feed.provider.as_str() {
							MONZO => client.monzo_disconnect(&token, connection).await?,
							SIMPLEFIN => client.simplefin_disconnect(&token, connection).await?,
							_ => client.plaid_remove_connection(&token, connection).await?,
						}
					}
					return Ok(None);
				}
				Ask::Attach(account) => client.bank_feed_attach(&token, id, &account).await?,
				Ask::Confirm(account) => {
					client
						.bank_feed_attach_confirmed(&token, id, &account)
						.await?
				}
				Ask::Open => client.bank_feed_open(&token, id).await?,
				Ask::OpenAs(kind) => client.bank_feed_open_as(&token, id, &kind).await?,
				Ask::Ignore => client.bank_feed_unlink(&token, id).await?,
				Ask::Join { entry, transaction } => {
					client
						.bank_feed_resolve(&token, &entry, WaitingAnswer::Entry(&transaction))
						.await?
				}
				Ask::Add { entry } => {
					client
						.bank_feed_resolve(&token, &entry, WaitingAnswer::Add)
						.await?
				}
				Ask::Skip { entry } => {
					client
						.bank_feed_resolve(&token, &entry, WaitingAnswer::Ignore)
						.await?
				}
			}))
		})
		.await
}

/// How long ago `at` was, in words. A day or more is a date.
fn ago(at: &str) -> String {
	let then = chrono::DateTime::parse_from_rfc3339(at).map(|at| at.timestamp_millis());
	let (Ok(then), Some(now)) = (then, crate::services::current_unix_ms()) else {
		return display_date(at);
	};
	match (now - then).max(0) / 60_000 {
		0 => En.bank_line_now().to_owned(),
		minutes @ 1..60 => En.bank_line_minutes(minutes),
		minutes @ 60..1440 => En.bank_line_hours(minutes / 60),
		_ => display_date(at),
	}
}

fn standing(banks: Banks, feed: &BankFeed) -> String {
	if let Some(said) = banks.0.with(|state| token::standing(state, feed)) {
		return said;
	}
	match feed.link {
		None => En.bank_line_gone().into(),
		Some(Health::Ended) if !feed.mine => En.bank_line_ended_other().into(),
		Some(Health::Ended) => En.bank_line_ended().into(),
		Some(Health::Failing) => En.bank_line_failing().into(),
		_ => match feed.last_read_at.as_deref() {
			Some(at) => En.bank_line_updated(&ago(at)),
			None => En.bank_line_waiting().into(),
		},
	}
}

/// The sheet `feed` is connected in, for a kind of connection that has one.
fn connect_sheet(feed: &BankFeed) -> Option<&'static str> {
	match feed.provider.as_str() {
		MONZO => Some(CONNECT_MONZO),
		SIMPLEFIN => Some(CONNECT_TOKEN),
		_ => None,
	}
}

/// The next thing to do about `feed`, if anything.
fn remedy(ctx: &Context, banks: Banks, feed: &BankFeed, busy: bool) -> Option<Element> {
	let nav = ctx.navigation.clone();
	let go = |sheet: &str| {
		let route = ctx.route.clone().with_sheet(sheet);
		move || nav.navigate(route.clone())
	};
	match feed.link {
		None => Some(calm::action(En.bank_line_connect()).on_press(go(CHOOSE))),
		Some(Health::Ended) => connect_sheet(feed)
			.filter(|_| feed.mine)
			.map(|sheet| SketchButton(En.bank_line_reconnect(&feed.name)).on_press(go(sheet))),
		Some(Health::Waiting) if feed.mine && connect_sheet(feed).is_some() => {
			let sheet = connect_sheet(feed)?;
			Some(calm::action(En.bank_line_continue()).on_press(go(sheet)))
		}
		_ if banks.0.with(|state| token::asks(state, feed)).is_some() => {
			Some(calm::action(En.bank_token_see()).on_press(go(CONNECT_TOKEN)))
		}
		_ => {
			let spent = banks.0.with(|state| token::spent(state, feed));
			let (ctx, feed) = (ctx.clone(), feed.clone());
			let waits = busy.then(|| En.bank_line_updating().to_owned());
			Some(
				calm::action(En.bank_line_update())
					.unavailable(waits.or(spent))
					.on_press(move || banks.run(&ctx, feed.clone(), Ask::Update)),
			)
		}
	}
}

/// The line under an account's balance about its bank, or the way to connect
/// one. Nothing until the bank accounts are read.
pub(super) fn line(ctx: &Context, account: &Account, writable: bool) -> Option<Element> {
	let banks = Banks::current(ctx);
	let state = banks.0.get();
	state.feeds.as_ref()?;
	let nav = ctx.navigation.clone();
	let Some(feed) = banks.feed(account) else {
		let route = ctx.route.clone().with_sheet(CHOOSE);
		return writable.then(|| {
			ledger_layout::quiet_action(En.bank_line_connect(), Icon::Accounts)
				.class("self-start")
				.on_press(move || nav.navigate(route.clone()))
		});
	};
	let details = ctx.route.clone().with_sheet(DETAILS);
	let review = (nav.clone(), details.clone());
	Some(
		View()
			.test_id("account-bank")
			.class("gap-0.5")
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-x-3 gap-y-1.5")
					.child(
						View()
							.class("min-w-0 flex-1 basis-[9rem]")
							.child(Text(feed.name.clone()).class("text-sm font-semibold"))
							.child(
								Status(if state.busy {
									En.bank_line_updating().to_owned()
								} else {
									standing(banks, &feed)
								})
								.class("text-sm")
								.class(TEXT_INK_2),
							),
					)
					// Together, so that none ends up on a line of its own.
					.child(
						View()
							.class("max-w-full flex-row items-center gap-x-3")
							.children((writable && feed.to_review > 0).then(|| {
								calm::action(En.bank_line_review(feed.to_review))
									.on_press(move || review.0.navigate(review.1.clone()))
							}))
							.children(
								writable
									.then(|| remedy(ctx, banks, &feed, state.busy))
									.flatten()
									// Leaves room for the button after it.
									.map(|remedy| remedy.class("w-auto! min-w-0 shrink")),
							)
							.child(
								ledger_layout::icon_button(En.bank_line_details(), Icon::More)
									.on_press(move || nav.navigate(details.clone())),
							),
					),
			)
			.children(state.problem.map(|problem| Alert(problem).class("text-sm"))),
	)
}

/// The way to connect a bank before there is an account for it.
pub(super) fn entry(ctx: &Context) -> Element {
	let (nav, route) = (ctx.navigation.clone(), ctx.route.clone().with_sheet(CHOOSE));
	calm::action(En.bank_choose_title()).on_press(move || nav.navigate(route.clone()))
}

/// A line over the accounts list when a bank waits for something only this
/// person can do, such as giving back the access it has ended.
pub(super) fn attention(ctx: &Context) -> Option<Element> {
	let banks = Banks::current(ctx);
	let (sheet, about, act) = banks.0.with(|state| {
		let mut placed = state.feeds.iter().flatten().filter(|feed| {
			feed.mine && feed.account_id.is_some() && connect_sheet(feed).is_some()
		});
		placed.find_map(|feed| {
			let sheet = connect_sheet(feed)?;
			if feed.link == Some(Health::Ended) {
				let about = token::standing(state, feed);
				let about = about.unwrap_or_else(|| En.bank_line_ended().into());
				return Some((sheet, about, En.bank_line_reconnect(&feed.name)));
			}
			token::asks(state, feed).map(|about| (sheet, about, En.bank_token_see().into()))
		})
	})?;
	let (nav, route) = (ctx.navigation.clone(), ctx.route.clone().with_sheet(sheet));
	Some(
		View()
			.test_id("bank-ended")
			.class("w-full flex-row flex-wrap items-center justify-between gap-x-4 gap-y-2.5 rounded-xl border-2 px-4 py-3")
			.class(crate::theme::BORDER_SUN_PEN)
			.class(crate::theme::BG_SUN_WASH)
			.child(Text(about).class("min-w-0 flex-1 basis-[16rem] text-base"))
			.child(calm::action(act).on_press(move || nav.navigate(route.clone()))),
	)
}

/// Everything about the bank behind `account`.
pub(super) fn sheet(ctx: &Context, account: &Account, writable: bool) -> Element {
	let banks = Banks::current(ctx);
	let state = banks.0.get();
	let feed = banks.feed(account);
	let close = ctx.clone();
	let close_button = ctx.clone();
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(calm::sheet_title(
			feed.as_ref()
				.map_or(En.bank_line_details(), |f| f.name.as_str()),
		))
		.child(
			ledger_layout::icon_button(En.bank_link_close(), Icon::Close)
				.on_press(move || close_button.close_sheet()),
		);
	let mut body = View().class("gap-4").children(state.problem.map(Alert));
	match feed {
		Some(feed) => {
			body = body.child(about(ctx, banks, &feed, writable, state.busy));
			if writable && feed.to_review > 0 {
				body = body.child(waiting(ctx, banks, &feed, state.busy));
			}
			if writable && feed.connection_id.is_some() {
				body = body.child(disconnect(ctx, banks, &feed, &state));
			}
		}
		None if state.feeds.is_none() => body = body.child(calm::status(En.bank_line_updating())),
		None => {
			let (nav, route) = (ctx.navigation.clone(), ctx.route.clone().with_sheet(CHOOSE));
			body = body.children(writable.then(|| {
				calm::action(En.bank_line_connect()).on_press(move || nav.replace(route.clone()))
			}));
		}
	}
	ledger_layout::sheet(
		En.bank_line_details(),
		"account-bank-sheet",
		ledger_layout::Form::Fit,
		ledger_layout::Parts::new(ledger_layout::pane(body)).header(header),
		move || close.close_sheet(),
	)
}

fn about(ctx: &Context, banks: Banks, feed: &BankFeed, writable: bool, busy: bool) -> Element {
	let money = |minor| budget_amount(minor, &feed.currency_code);
	View()
		.class("gap-1")
		.children(
			feed.balance_minor
				.map(|minor| calm::headline(&En.bank_link_says(&feed.name), &money(minor))),
		)
		.children(
			feed.aside_minor
				.filter(|minor| *minor != 0)
				.map(|minor| Text(En.bank_link_aside(&money(minor))).class("text-sm")),
		)
		.child(
			Status(if busy {
				En.bank_line_updating().to_owned()
			} else {
				standing(banks, feed)
			})
			.class("text-sm")
			.class(TEXT_INK_2),
		)
		.children((feed.held > 0).then(|| Text(En.bank_link_held(feed.held)).class("text-sm")))
		.children(
			writable
				.then(|| remedy(ctx, banks, feed, busy))
				.flatten()
				.map(|action| action.class("self-start")),
		)
}

/// The bank's transactions that may be ones the person already entered.
fn waiting(ctx: &Context, banks: Banks, feed: &BankFeed, busy: bool) -> Element {
	let id = feed.id.clone();
	let (rows, retry) = read(
		("bank-waiting", feed.id.clone(), feed.to_review),
		&ctx.session,
		async move |client, token| client.bank_feed_waiting(&token, &id).await,
	);
	let section = View()
		.class("gap-2")
		.child(calm::section_heading(En.bank_link_review_title()));
	match rows {
		Read::Loading => section.child(calm::status(En.bank_line_updating())),
		Read::Failed => section.child(calm::error_retry(En.bank_link_review_error(), move || {
			retry.update(|n| *n += 1)
		})),
		Read::Ready(rows) => section.children(
			rows.into_iter()
				.filter(|row| row.reason == "match")
				.map(|row| question(ctx, banks, feed, &row, busy)),
		),
	}
}

fn question(
	ctx: &Context,
	banks: Banks,
	feed: &BankFeed,
	row: &WaitingEntry,
	busy: bool,
) -> Element {
	let answer = |label: String, ask: Ask| {
		let (ctx, feed) = (ctx.clone(), feed.clone());
		calm::action(label)
			.class("self-start")
			.unavailable(busy.then_some(En.bank_line_updating()))
			.on_press(move || banks.run(&ctx, feed.clone(), ask.clone()))
	};
	let name = row.merchant.as_deref().unwrap_or(&row.description);
	let amount = budget_amount(row.amount_minor, &feed.currency_code);
	View()
		.class("relative gap-0.5 pb-2")
		.child(calm::row_rule(calm::Rule::Light))
		.child(
			Text(En.bank_link_review_each(name, &amount, &display_date(&row.date)))
				.class("text-base font-semibold"),
		)
		.children(row.candidates.iter().filter_map(|candidate| {
			let transaction = candidate.transaction.id.clone()?;
			let label = En.bank_link_review_same(
				&table::title(candidate),
				&display_date(&candidate.transaction.date),
			);
			Some(answer(
				label,
				Ask::Join {
					entry: row.id.clone(),
					transaction,
				},
			))
		}))
		.child(answer(
			En.bank_link_review_add().into(),
			Ask::Add {
				entry: row.id.clone(),
			},
		))
		.child(answer(
			En.bank_link_review_skip().into(),
			Ask::Skip {
				entry: row.id.clone(),
			},
		))
}

fn disconnect(ctx: &Context, banks: Banks, feed: &BankFeed, state: &State) -> Element {
	let waits = state.busy.then_some(En.bank_line_updating());
	if !state.confirm {
		return calm::danger_action(En.bank_link_disconnect())
			.class("self-start")
			.unavailable(waits)
			.on_press(move || banks.0.update(|state| state.confirm = true));
	}
	// The same connection can feed other accounts, which stop with it.
	let others = state
		.feeds
		.iter()
		.flatten()
		.filter(|other| {
			other.id != feed.id
				&& other.connection_id == feed.connection_id
				&& other.account_id.is_some()
		})
		.map(|other| other.name.clone())
		.collect::<Vec<_>>();
	let (ctx, feed) = (ctx.clone(), feed.clone());
	View()
		.class("gap-1")
		.child(Text(En.bank_link_disconnect_ask(&feed.name)).class("text-base"))
		.children(
			(!others.is_empty())
				.then(|| Text(En.bank_link_disconnect_also(&others.join(", "))).class("text-base")),
		)
		.child(
			View()
				.class("flex-row flex-wrap gap-2")
				.child(
					calm::danger_action(En.bank_link_disconnect())
						.unavailable(waits)
						.on_press(move || banks.run(&ctx, feed.clone(), Ask::Disconnect)),
				)
				.child(
					calm::action(En.bank_link_keep())
						.unavailable(waits)
						.on_press(move || banks.0.update(|state| state.confirm = false)),
				),
		)
}

/// The accounts `feed` may update, with their ids: open ones in its currency
/// that no other bank updates.
fn placeable<'a>(
	banks: Banks,
	accounts: &'a [Account],
	feed: &BankFeed,
) -> Vec<(String, &'a Account)> {
	let taken = banks.0.with(|state| {
		let feeds = state.feeds.iter().flatten();
		feeds
			.filter(|feed| feed.connection_id.is_some())
			.filter_map(|feed| feed.account_id.clone())
			.collect::<Vec<_>>()
	});
	accounts
		.iter()
		.filter(|account| {
			account.closed_at.is_none()
				&& account.currency_code == feed.currency_code
				&& account.balance_source == "transactions"
		})
		.filter_map(|account| Some((account.id.clone().filter(|id| !taken.contains(id))?, account)))
		.collect()
}

/// Where a bank account goes that updates none of the person's yet.
fn place(
	ctx: &Context,
	banks: Banks,
	accounts: &[Account],
	feed: &BankFeed,
	busy: bool,
) -> Element {
	let choice = |label: String, ask: Ask| {
		let (ctx, feed) = (ctx.clone(), feed.clone());
		calm::action(label)
			.class("self-start")
			.unavailable(busy.then_some(En.bank_line_updating()))
			.on_press(move || banks.run(&ctx, feed.clone(), ask.clone()))
	};
	if let Some(already) = &feed.already_updates {
		let account = accounts
			.iter()
			.find(|account| account.id.as_ref() == Some(already))
			.map_or(&feed.name, |account| &account.name);
		return View()
			.class("gap-1")
			.child(calm::section_heading(&En.bank_place_already(&feed.name)))
			.child(Text(En.bank_place_already_about(account)).class("text-base"))
			.child(choice(En.bank_place_already_ok().into(), Ask::Ignore));
	}
	let open = placeable(banks, accounts, feed)
		.into_iter()
		.map(|(id, account)| choice(En.bank_place_to(&account.name), Ask::Attach(id)))
		.collect::<Vec<_>>();
	View()
		.class("gap-1")
		.child(calm::section_heading(&En.bank_place_title(&feed.name)))
		.children((!open.is_empty()).then(|| {
			Text(En.bank_place_about())
				.class("text-sm")
				.class(TEXT_INK_2)
		}))
		.children(open)
		.child(choice(En.bank_place_new().into(), Ask::Open))
		.child(choice(En.bank_place_none().into(), Ask::Ignore))
}

/// Whether the person still has to say where `feed` goes.
fn unplaced(feed: &BankFeed) -> bool {
	feed.state == BankFeedState::Choose
}

/// The account page `feed` updates.
fn destination(ctx: &Context, feed: Option<&BankFeed>) -> Accounts {
	Accounts::for_account(
		&ctx.route.entity_id,
		feed.and_then(|feed| feed.account_id.clone()),
	)
}
