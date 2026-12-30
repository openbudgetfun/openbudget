//! Connecting banks with a setup token: where to get one, the box it is
//! pasted into, how each connection is doing, and where its bank accounts go.
//!
//! The token opens the person's bank data for whoever has it. It is typed
//! here, sent once and forgotten, whether or not it was taken: it is never in
//! an address, a message or anything that is kept.

mod provider;

use leptoskit::reactive::UpdateUntracked as _;
use openbudget_api::AccountKind;
use openbudget_api::SimplefinConnection as Connection;
use openbudget_api::SimplefinOffer;
use openbudget_api::SimplefinProblem as Problem;
use openbudget_api::SimplefinProblemKind as ProblemKind;
use openbudget_api::SimplefinStatus as Status_;

use self::provider::Provider;
use self::provider::listed;
use super::monzo::open_beside;
use super::monzo::seen;
use super::monzo::step;
use super::*;
use crate::components::account_register::account::kind_name;
use crate::components::account_register::account::kinds;
use crate::components::account_register::entry::labeled;
use crate::components::calm_forms;
use crate::components::sketch::SketchPrimary;

/// How often a page that waits for transactions is brought up to date.
const EVERY_MS: u64 = 2_000;

/// What is being typed, if anything.
#[derive(Clone, Default, PartialEq)]
enum Form {
	#[default]
	Closed,
	New,
	/// A token for the connection of this id, in place of the one it had.
	Renew(String),
}

#[derive(Clone, Default)]
struct Setup {
	offer: Option<SimplefinOffer>,
	/// Which reading of it is the current one: a later one takes over.
	turn: u64,
	failed: bool,
	form: Form,
	/// The company the person picked, by name.
	company: Option<String>,
	token: String,
	busy: bool,
	problem: Option<&'static str>,
	/// The connection the person is asked about before it is disconnected.
	confirm: Option<String>,
	/// The bank account, by id, that is being given its place.
	placing: Option<(String, Placing)>,
}

/// What a person asks of a connection.
enum Act {
	Update(String),
	Disconnect(String),
}

/// Where a bank account is being put.
#[derive(Clone, PartialEq)]
enum Placing {
	/// Into the account of this id, once the person confirms it.
	Into(String),
	/// Into a new account, once the person says what type it is.
	New(Option<AccountKind>),
}

/// The connections as they are on screen, with what their parts share.
#[derive(Clone, Copy)]
struct Shown<'a> {
	ctx: &'a Context,
	setup: RwSignal<Setup>,
	state: &'a Setup,
	banks: Banks,
	accounts: &'a [Account],
	/// The bank account, by id, whose place is being asked for.
	asking: Option<&'a str>,
}

impl<'a> Shown<'a> {
	/// How far the person is with the bank account being asked about.
	fn placing(self) -> Option<&'a Placing> {
		let (id, placing) = self.state.placing.as_ref()?;
		(self.asking == Some(id.as_str())).then_some(placing)
	}
}

/// The types a bank account can be, as the server takes them.
pub(super) fn types() -> impl Iterator<Item = (AccountKind, &'static str, &'static str)> {
	use AccountKind::Cash;
	use AccountKind::Property;
	use AccountKind::Vehicle;
	kinds()
		.into_iter()
		.filter(|(kind, ..)| !matches!(kind, Cash | Property | Vehicle))
}

/// The types most bank accounts have, which are drawn as picture tiles.
fn usual(kind: AccountKind) -> bool {
	use AccountKind::*;
	matches!(kind, Checking | Savings | CreditCard | Investment)
}

fn wire_name(kind: AccountKind) -> String {
	serde_json::json!(kind)
		.as_str()
		.unwrap_or_default()
		.to_owned()
}

pub(in crate::components::account_register) fn sheet(
	ctx: &Context,
	accounts: &[Account],
) -> Element {
	let key = (
		ctx.session.generation(),
		&ctx.route.entity_id,
		CONNECT_TOKEN,
	);
	let setup = remember_keyed(&key, Setup::default);
	let banks = Banks::current(ctx);
	remember_keyed(&(&key, foreground::returns_seen()), || {
		follow(ctx, setup, banks);
		true
	});
	let state = setup.get();
	let close = ctx.clone();
	let close_button = ctx.clone();
	let title = En.bank_token_title();
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(calm::sheet_title(title))
		.child(
			ledger_layout::icon_button(En.bank_token_close(), Icon::Close)
				.on_press(move || close_button.close_sheet()),
		);
	let body = View()
		.class("gap-5")
		.child(content(ctx, setup, &state, banks, accounts));
	ledger_layout::sheet(
		title,
		"bank-token-sheet",
		ledger_layout::Form::Full,
		ledger_layout::Parts::new(ledger_layout::pane(body)).header(header),
		move || close.close_sheet(),
	)
}

/// Whether more of `connection` is on its way right now, rather than later.
fn arriving(connection: &Connection) -> bool {
	connection.status == Status_::Reading && connection.requests_left > 0 && !connection.failing
}

/// Reads how the connections are doing, and goes on while one is being read
/// for the first time.
fn follow(ctx: &Context, setup: RwSignal<Setup>, banks: Banks) {
	let ctx = ctx.clone();
	let generation = ctx.session.generation();
	let turn = setup.with_untracked(|state| state.turn) + 1;
	setup.update_untracked(|state| state.turn = turn);
	tasks::spawn(async move {
		loop {
			let entity = ctx.route.entity_id.clone();
			let offered = setup.try_with_untracked(|state| state.offer.is_some());
			let result = ctx
				.session
				.request(|client, token| {
					let entity = entity.clone();
					async move {
						let offer = match offered {
							Some(true) => None,
							_ => Some(client.simplefin_offer(&token, &entity).await?),
						};
						let rows = client.simplefin_connections(&token, &entity).await?;
						// Read together, so that what one says fits the other.
						Ok((offer, rows, client.bank_feeds(&token, &entity).await?))
					}
				})
				.await;
			// The sheet has closed, or a later reading took over.
			let current = setup.try_with_untracked(|state| state.turn) == Some(turn);
			if ctx.session.generation() != generation || !current {
				return;
			}
			if let Ok((offer, rows, feeds)) = result {
				let statuses = |rows: &[Connection]| {
					rows.iter()
						.map(|row| (row.id.clone(), row.status))
						.collect::<Vec<_>>()
				};
				let news = banks.0.try_with_untracked(|state| {
					let known = state.tokens.as_deref();
					known.is_some_and(|known| statuses(known) != statuses(&rows))
				});
				let _ = banks.0.try_update(|state| {
					state.tokens = Some(rows);
					state.feeds = Some(feeds);
				});
				let _ = setup.try_update(|state| {
					state.failed = false;
					state.offer = offer.or(state.offer.take());
				});
				if news == Some(true) {
					ctx.accounts.refresh(&ctx.session, &entity);
				}
			} else {
				let _ = setup.try_update(|state| state.failed = state.offer.is_none());
			}
			let waits = banks
				.0
				.try_with_untracked(|state| state.tokens.iter().flatten().any(arriving));
			if waits != Some(true) || !pause(EVERY_MS).await {
				return;
			}
		}
	});
}

fn content(
	ctx: &Context,
	setup: RwSignal<Setup>,
	state: &Setup,
	banks: Banks,
	accounts: &[Account],
) -> Element {
	let shared = banks.0.get();
	let (Some(offer), Some(connections)) = (&state.offer, &shared.tokens) else {
		return if state.failed {
			let ctx = ctx.clone();
			calm::error_retry(En.bank_token_error(), move || {
				setup.update(|state| state.failed = false);
				follow(&ctx, setup, banks);
			})
		} else {
			calm::status(En.bank_token_loading())
		};
	};
	let renewed = match &state.form {
		Form::Renew(id) => connections.iter().find(|c| c.id == *id && c.mine),
		_ => None,
	};
	let typing = connections.is_empty() || state.form == Form::New || renewed.is_some();
	if offer.available && typing {
		return steps(ctx, setup, banks, state, offer, renewed).children(
			(!connections.is_empty()).then(|| {
				calm::action(En.bank_token_keep_as_is())
					.class("self-start")
					.unavailable(state.busy.then_some(En.bank_token_connecting()))
					.on_press(move || leave_form(setup))
			}),
		);
	}
	if connections.is_empty() {
		return Text(En.bank_token_unavailable()).class("text-base");
	}
	let feeds = |connection: &Connection| {
		shared
			.feeds
			.iter()
			.flatten()
			.filter(|feed| feed.connection_id.as_ref() == Some(&connection.id))
			.collect::<Vec<_>>()
	};
	// One question at a time. Older transactions are still on their way until
	// a connection has all been read, and an account made before that would
	// open in the middle of them.
	let read = connections.iter().filter(|c| c.status != Status_::Reading);
	let mut waiting = read.flat_map(feeds).filter(|feed| unplaced(feed));
	let asking = waiting.next().map(|feed| feed.id.as_str());
	let shown = Shown {
		ctx,
		setup,
		state,
		banks,
		accounts,
		asking,
	};
	// What went wrong with one account is said where it was chosen.
	let placing = shown.placing().is_some();
	let problem = shared.problem.filter(|_| !placing);
	let mut body = View()
		.class("gap-6")
		.children(state.problem.or(problem).map(Alert))
		.children(
			connections
				.iter()
				.map(|connection| one(shown, connection, &feeds(connection))),
		);
	let all = connections.iter().flat_map(feeds).collect::<Vec<_>>();
	let linked = all.iter().find(|feed| feed.account_id.is_some());
	if let Some(feed) = linked
		&& !all.iter().any(|feed| unplaced(feed))
	{
		let (nav, route) = (ctx.navigation.clone(), destination(ctx, Some(feed)));
		body = body.child(
			SketchPrimary(En.monzo_see_account()).on_press(move || nav.replace(route.clone())),
		);
	}
	body.children(offer.available.then(|| {
		calm::action(En.bank_token_another())
			.class("self-start")
			.unavailable(state.busy.then_some(En.bank_line_updating()))
			.on_press(move || open_form(setup, Form::New))
	}))
}

fn open_form(setup: RwSignal<Setup>, form: Form) {
	setup.update(|state| {
		state.form = form;
		state.problem = None;
		state.confirm = None;
	});
}

/// Back from the form, with nothing left in its box.
fn leave_form(setup: RwSignal<Setup>) {
	open_form(setup, Form::Closed);
	setup.update(|state| state.token.clear());
}

fn plain(text: impl Into<String>) -> Element {
	Text(text.into()).class("text-base")
}

fn quiet(text: impl Into<String>) -> Element {
	Text(text.into()).class("text-sm").class(TEXT_INK_2)
}

/// Everything there is to do, in order, for someone who has never heard of a
/// setup token. `docs/connect/token.md` says the same.
fn steps(
	ctx: &Context,
	setup: RwSignal<Setup>,
	banks: Banks,
	state: &Setup,
	offer: &SimplefinOffer,
	renewed: Option<&Connection>,
) -> Element {
	let country = ctx
		.session
		.budget_entity(&ctx.route.entity_id)
		.map(|entity| entity.country_code)
		.unwrap_or_default();
	let companies = match renewed {
		Some(connection) => vec![Provider::of(&connection.host)],
		None => Provider::all(&offer.hosts),
	};
	let picked = companies
		.iter()
		.find(|company| state.company.as_ref() == Some(&company.name))
		.or_else(|| companies.iter().find(|company| company.covers(&country)))
		.or(companies.first())
		.cloned()
		.unwrap_or_else(|| Provider::of(""));
	let which = (companies.len() > 1).then(|| {
		let choices = companies.iter().map(|company| {
			let (name, chosen) = (company.name.clone(), *company == picked);
			match company.covers_about() {
				Some(covers) => calm_forms::choice_detail(&name, covers, chosen),
				None => calm_forms::choice(&name, chosen),
			}
			.on_press(move || setup.update(|state| state.company = Some(name.clone())))
		});
		View()
			.class("gap-1")
			.child(Text(En.bank_token_which()).class("text-base font-bold"))
			.child(calm_forms::choice_group(En.bank_token_which(), choices))
	});
	let covers = which
		.is_none()
		.then(|| picked.covers_about().map(quiet))
		.flatten();
	let waits = state.busy.then_some(En.bank_token_connecting());
	let (enter, press) = (ctx.clone(), ctx.clone());
	let renews = renewed.map(|connection| connection.id.clone());
	let renews_too = renews.clone();
	let token = PasswordInput()
		.aria_label(En.bank_token_field())
		// A browser keeps what is typed in a password field unless it is told
		// that it works once.
		.autocomplete("one-time-code")
		.placeholder(En.bank_token_hint())
		.value(state.token.clone())
		.class("w-full min-w-0 min-h-11 min-[900px]:min-h-8 rounded-md border px-2 text-sm")
		.class(crate::theme::BORDER_CONTROL)
		.class(crate::theme::BG_PAPER)
		.unavailable(waits)
		.on_change(move |text| setup.update(|state| state.token = text.to_owned()));
	View()
		.class("gap-5")
		.child(
			View()
				.class("gap-1")
				.children(renewed.map(|_| plain(En.bank_token_ended(&picked.name))))
				.children(renewed.is_none().then(|| plain(En.bank_token_intro())))
				.child(Text(En.bank_token_pays()).class("text-base font-semibold")),
		)
		.children(which)
		.child(
			View()
				.role(leptoskit::native::Role::List)
				.class("gap-6")
				.child(step(
					1,
					En.bank_token_step_provider(),
					[
						picked
							.site()
							.map(|url| out(En.bank_token_open(&picked.name), url)),
						Some(plain(picked.sign_up())),
						covers,
						picked
							.prices()
							.map(|url| out(En.bank_token_prices(&picked.name), url)),
					]
					.into_iter()
					.flatten(),
				))
				.child(step(
					2,
					En.bank_token_step_token(),
					[plain(picked.make_token()), seen(En.bank_token_seen())],
				))
				.child(step(
					3,
					En.bank_token_step_paste(),
					[
						plain(En.bank_token_once()),
						labeled(
							En.bank_token_field(),
							calm_forms::submits(token, move || {
								connect(&enter, setup, banks, renews.clone())
							}),
						),
						View()
							.class("gap-2")
							.children(state.problem.map(Alert))
							.child(
								SketchPrimary(En.bank_token_connect())
									.unavailable(waits)
									.on_press(move || {
										connect(&press, setup, banks, renews_too.clone())
									}),
							),
					],
				))
				.child(step(
					4,
					En.bank_token_step_place(),
					[plain(En.bank_token_place_how())],
				)),
		)
}

/// A link to one of the company's own pages.
fn out(label: String, url: &'static str) -> Element {
	calm::forward_action(label)
		.role(leptoskit::native::Role::Link)
		.class("self-start")
		.on_press(move || open_beside(url))
}

/// Sends what was pasted. The box is empty from here on: a token works once,
/// and one that was refused is no use either.
fn connect(ctx: &Context, setup: RwSignal<Setup>, banks: Banks, renews: Option<String>) {
	if setup.with_untracked(|state| state.busy) {
		return;
	}
	let mut pasted = String::new();
	setup.update(|state| {
		pasted = std::mem::take(&mut state.token).trim().to_owned();
		state.busy = !pasted.is_empty();
		state.problem = pasted.is_empty().then(|| En.bank_token_empty());
	});
	if pasted.is_empty() {
		return;
	}
	let ctx = ctx.clone();
	let generation = ctx.session.generation();
	tasks::spawn(async move {
		let entity = ctx.route.entity_id.clone();
		let result = ctx
			.session
			.request_once(generation, |api, token| {
				async move {
					api.simplefin_connect(&token, &entity, &pasted, renews.as_deref())
						.await
				}
			})
			.await;
		if ctx.session.generation() != generation {
			return;
		}
		// Without an answer the connection may still be there, so what comes
		// next is the list it would be in.
		let refused = result
			.as_ref()
			.is_err_and(|error| exception(error).is_some());
		let _ = setup.try_update(|state| {
			state.busy = false;
			state.problem = match &result {
				Ok(_) => None,
				Err(_) if refused => Some(En.bank_token_refused()),
				Err(_) => Some(En.bank_token_unsure()),
			};
			if !refused {
				state.form = Form::Closed;
			}
		});
		if let Ok(connection) = result {
			banks.put_token(connection);
		}
		if setup.try_get_untracked().is_some() {
			follow(&ctx, setup, banks);
		}
	});
}

fn run(ctx: &Context, setup: RwSignal<Setup>, banks: Banks, act: Act) {
	if setup.with_untracked(|state| state.busy) {
		return;
	}
	setup.update(|state| {
		state.busy = true;
		state.problem = None;
		state.confirm = None;
	});
	let ctx = ctx.clone();
	let generation = ctx.session.generation();
	tasks::spawn(async move {
		let result = ctx
			.session
			.request_once(generation, |api, token| {
				async move {
					match act {
						Act::Update(id) => api.simplefin_sync(&token, &id).await.map(drop),
						Act::Disconnect(id) => api.simplefin_disconnect(&token, &id).await,
					}
				}
			})
			.await;
		if ctx.session.generation() != generation {
			return;
		}
		let _ = setup.try_update(|state| {
			state.busy = false;
			state.problem = result.as_ref().err().map(|error| {
				if theirs(error) {
					En.bank_link_disconnect_theirs()
				} else {
					En.bank_line_failed()
				}
			});
		});
		// A failure can mean that access has ended, too.
		if setup.try_get_untracked().is_some() {
			follow(&ctx, setup, banks);
		} else {
			banks.load(&ctx);
		}
		ctx.accounts.refresh(&ctx.session, &ctx.route.entity_id);
	});
}

/// How `connection` is doing, in one sentence.
fn stands(connection: &Connection, company: &str) -> String {
	match connection.status {
		Status_::Reading => En.bank_token_reading(connection.transactions),
		Status_::Linked => En.bank_token_linked(connection.transactions),
		Status_::Lapsed if connection.mine => En.bank_token_lapsed(company),
		Status_::Lapsed => En.bank_token_lapsed_other(company),
		Status_::Ended if connection.mine => En.bank_token_ended(company),
		Status_::Ended => En.bank_token_ended_other(company),
		Status_::Other => En.bank_token_unknown().into(),
	}
}

/// What to know beside how a connection is doing.
fn beside(connection: &Connection, company: &str) -> Option<String> {
	let spent = connection.requests_left <= 0;
	match connection.status {
		Status_::Reading if spent => Some(En.bank_token_tomorrow(company)),
		Status_::Linked if spent => Some(En.bank_token_spent(company)),
		Status_::Reading | Status_::Linked if connection.failing => {
			Some(En.bank_token_failing().into())
		}
		Status_::Reading => Some(En.bank_token_reading_about().into()),
		Status_::Linked => Some(En.bank_token_linked_about().into()),
		Status_::Lapsed | Status_::Ended | Status_::Other => None,
	}
}

/// What stands in the way of one bank or account, in the app's words.
fn said(problem: &Problem, company: &str) -> Option<String> {
	Some(match problem.kind {
		ProblemKind::SignIn => {
			En.bank_token_sign_in(problem.name.as_deref().unwrap_or(company), company)
		}
		ProblemKind::Bank => En.bank_token_bank_fails(company),
		ProblemKind::Account => En.bank_token_account_fails().into(),
		ProblemKind::Incomplete => En.bank_token_incomplete().into(),
		ProblemKind::Missing => En.bank_token_missing(company),
		ProblemKind::Unsupported => En.bank_token_unsupported().into(),
		ProblemKind::Provider | ProblemKind::Other => return None,
	})
}

/// Whether `problem` is about the bank account `feed`, or the bank it is at.
/// The server names an account as it names the bank account, and that name
/// has its bank's in it.
fn is_about(problem: &Problem, feed: &BankFeed) -> bool {
	let Some(name) = &problem.name else {
		return false;
	};
	match problem.kind {
		ProblemKind::SignIn | ProblemKind::Bank => {
			feed.name.to_lowercase().contains(&name.to_lowercase())
		}
		_ => feed.name == *name,
	}
}

/// A problem, with the provider's own words under the app's. They are only
/// ever shown as plain text.
fn trouble(problem: &Problem, company: &str) -> Element {
	let ours = matches!(
		problem.kind,
		ProblemKind::Incomplete | ProblemKind::Missing | ProblemKind::Unsupported
	);
	let said = said(problem, company);
	let words = (!ours && !problem.message.is_empty()).then(|| problem.message.clone());
	View()
		.class("flex-row items-start gap-2")
		.child(Icon::Alert.draw("mt-0.5 size-5 shrink-0", crate::theme::SUN.pen))
		.child(
			View()
				.class("min-w-0 flex-1")
				.children(said.map(plain))
				.children(words.map(quiet)),
		)
}

fn connection_of(state: &State, feed: &BankFeed) -> Option<Connection> {
	let id = feed.connection_id.as_ref()?;
	let mut all = state.tokens.iter().flatten();
	all.find(|connection| connection.id == *id).cloned()
}

/// What the line about `feed` on its account says in place of how recent it
/// is, when something stands in its way.
pub(super) fn standing(state: &State, feed: &BankFeed) -> Option<String> {
	let connection = connection_of(state, feed)?;
	let company = Provider::of(&connection.host).name;
	match connection.status {
		Status_::Lapsed | Status_::Ended => Some(stands(&connection, &company)),
		_ => {
			let mut about = connection.problems.iter().filter(|p| is_about(p, feed));
			about.find_map(|problem| said(problem, &company))
		}
	}
}

/// What only this person can put right about `feed`, at the provider.
pub(super) fn asks(state: &State, feed: &BankFeed) -> Option<String> {
	let connection = connection_of(state, feed).filter(|connection| connection.mine)?;
	let sign_in = connection
		.problems
		.iter()
		.any(|p| p.kind == ProblemKind::SignIn && is_about(p, feed));
	(connection.status == Status_::Lapsed || sign_in)
		.then(|| standing(state, feed))
		.flatten()
}

/// Whether something is wrong with `connection` that this person can only put
/// right at the company.
fn needs_company(connection: &Connection) -> bool {
	let mut problems = connection.problems.iter();
	connection.mine
		&& (matches!(connection.status, Status_::Lapsed | Status_::Ended)
			|| problems.any(|problem| problem.kind == ProblemKind::SignIn))
}

/// Why `feed` cannot be updated any more today, when it cannot.
pub(super) fn spent(state: &State, feed: &BankFeed) -> Option<String> {
	connection_of(state, feed)
		.filter(|connection| connection.requests_left <= 0)
		.map(|connection| En.bank_token_spent(&Provider::of(&connection.host).name))
}

/// One connection: how it is doing, each of its bank accounts with what
/// stands in its way, and what can be done.
fn one(shown: Shown<'_>, connection: &Connection, feeds: &[&BankFeed]) -> Element {
	let Shown {
		accounts, asking, ..
	} = shown;
	let company = Provider::of(&connection.host);
	let elsewhere = connection
		.problems
		.iter()
		.filter(|problem| !feeds.iter().any(|feed| is_about(problem, feed)))
		.map(|problem| {
			View()
				.class("gap-0.5")
				.children(
					problem
						.name
						.clone()
						.map(|name| Text(name).class("text-base font-semibold")),
				)
				.child(trouble(problem, &company.name))
		});
	let none =
		connection.status == Status_::Linked && feeds.is_empty() && connection.problems.is_empty();
	View()
		.test_id("bank-token-connection")
		.class("gap-3")
		.child(
			View()
				.class("gap-1")
				.child(calm::section_heading(&company.name))
				.child(if arriving(connection) {
					calm::status(stands(connection, &company.name)).test_id("bank-token-count")
				} else {
					Status(stands(connection, &company.name)).class("text-base")
				})
				.children(beside(connection, &company.name).map(quiet))
				.children((!connection.mine).then(|| quiet(En.bank_token_theirs())))
				.children(
					company
						.site()
						.filter(|_| needs_company(connection))
						.map(|url| out(En.bank_token_open(&company.name), url)),
				),
		)
		.children(none.then(|| plain(En.bank_token_no_accounts(&company.name))))
		.children(elsewhere)
		.children(feeds.iter().map(|feed| {
			let troubles = connection
				.problems
				.iter()
				.filter(|problem| is_about(problem, feed))
				.map(|problem| trouble(problem, &company.name));
			if asking == Some(feed.id.as_str()) {
				return place(shown, feed, &company.name).children(troubles);
			}
			let goes = feed.account_id.as_ref().and_then(|id| {
				let mut all = accounts.iter();
				all.find(|account| account.id.as_ref() == Some(id))
			});
			View()
				.class("relative gap-0.5 pb-2")
				.child(calm::row_rule(calm::Rule::Light))
				.child(Text(feed.name.clone()).class("text-base font-semibold"))
				.children(match (goes, feed.state) {
					(Some(account), _) => Some(quiet(En.bank_token_updates(&account.name))),
					(None, BankFeedState::Ignored) => Some(quiet(En.bank_token_unused())),
					(None, BankFeedState::Choose) if asking.is_some() => {
						Some(quiet(En.bank_token_next()))
					}
					(None, _) => None,
				})
				.children(troubles)
		}))
		.child(actions(shown, connection, &company.name))
}

fn actions(shown: Shown<'_>, connection: &Connection, company: &str) -> Element {
	let Shown {
		ctx,
		setup,
		state,
		banks,
		..
	} = shown;
	let waits = state.busy.then(|| En.bank_line_updating().to_owned());
	let act = |act: fn(String) -> Act| {
		let (ctx, id) = (ctx.clone(), connection.id.clone());
		move || run(&ctx, setup, banks, act(id.clone()))
	};
	let owner = ctx
		.session
		.budget_entity(&ctx.route.entity_id)
		.is_some_and(|entity| Some(entity.owner_id) == ctx.session.account_id());
	let may_end = connection.mine || owner;
	if state.confirm.as_ref() == Some(&connection.id) {
		return View()
			.class("gap-1")
			.child(plain(En.bank_token_disconnect_ask(company)))
			.child(quiet(En.bank_token_disconnect_there(company)))
			.child(
				View()
					.class("flex-row flex-wrap gap-2")
					.child(
						calm::danger_action(En.bank_link_disconnect())
							.class("max-w-full")
							.unavailable(waits.clone())
							.on_press(act(Act::Disconnect)),
					)
					.child(
						calm::action(En.bank_link_keep())
							.class("max-w-full")
							.unavailable(waits)
							.on_press(move || setup.update(|state| state.confirm = None)),
					),
			);
	}
	let offered = state.offer.as_ref().is_some_and(|offer| offer.available);
	let ask = connection.id.clone();
	let renew = connection.id.clone();
	let spent = (connection.requests_left <= 0).then(|| En.bank_token_spent(company));
	View()
		.class("flex-row flex-wrap items-center gap-x-4 gap-y-1")
		.children(
			matches!(connection.status, Status_::Linked | Status_::Lapsed)
				.then(|| {
					calm::action(if state.busy {
						En.bank_line_updating()
					} else {
						En.bank_line_update()
					})
					.class("max-w-full")
					.unavailable(waits.clone().or(spent))
					.on_press(act(Act::Update))
				})
				.filter(|_| offered),
		)
		.children(
			(connection.status == Status_::Ended && connection.mine && offered).then(|| {
				calm::action(En.bank_token_renew())
					.class("max-w-full")
					.unavailable(waits.clone())
					.on_press(move || open_form(setup, Form::Renew(renew.clone())))
			}),
		)
		.children(may_end.then(|| {
			calm::danger_action(En.bank_link_disconnect())
				.class("max-w-full")
				.unavailable(waits)
				.on_press(move || setup.update(|state| state.confirm = Some(ask.clone())))
		}))
}

/// Where the bank account `feed` goes. Its provider does not say what it is,
/// so the person does, and confirms before one of their accounts changes.
fn place(shown: Shown<'_>, feed: &BankFeed, company: &str) -> Element {
	let Shown {
		ctx,
		setup,
		banks,
		accounts,
		..
	} = shown;
	let placing = shown.placing();
	let (busy, problem) = banks.0.with(|state| (state.busy, state.problem));
	let waits = busy.then_some(En.bank_line_updating());
	let turn = |next: Option<Placing>| {
		let next = next.map(|placing| (feed.id.clone(), placing));
		move || {
			banks.0.update(|state| state.problem = None);
			setup.update(|state| state.placing = next.clone());
		}
	};
	let run = |ask: Ask| {
		let (ctx, feed) = (ctx.clone(), feed.clone());
		move || banks.run(&ctx, feed.clone(), ask.clone())
	};
	let choice = |label: String| {
		calm::action(label)
			.class("max-w-full self-start")
			.unavailable(waits)
	};
	let holds = feed.balance_minor.map(|minor| {
		let amount = budget_amount(minor, &feed.currency_code);
		match feed.balance_at.as_deref() {
			Some(at) => En.bank_token_holds(&amount, &display_date(at)),
			None => amount,
		}
	});
	let part = View()
		.class("gap-2")
		.child(
			View()
				.class("gap-0.5")
				.child(calm::section_heading(&En.bank_place_title(&feed.name)))
				.children(holds.map(quiet)),
		)
		.children(problem.filter(|_| placing.is_some()).map(Alert));
	match placing {
		None => {
			let open = placeable(banks, accounts, feed)
				.into_iter()
				.map(|(id, account)| {
					choice(En.bank_place_to(&account.name)).on_press(turn(Some(Placing::Into(id))))
				})
				.collect::<Vec<_>>();
			part.children((!open.is_empty()).then(|| quiet(En.bank_place_about())))
				.children(open)
				.child(choice(En.bank_place_new().into()).on_press(turn(Some(Placing::New(None)))))
				.child(choice(En.bank_place_none().into()).on_press(run(Ask::Ignore)))
		}
		Some(Placing::Into(id)) => {
			let account = accounts
				.iter()
				.find(|account| account.id.as_ref() == Some(id));
			let (name, kind) = account.map_or(("", ""), |a| (a.name.as_str(), a.kind.as_str()));
			part.child(plain(En.bank_token_confirm(&feed.name, name)))
				.child(quiet(En.bank_token_confirm_about(name, kind_name(kind))))
				.child(
					View()
						.class("flex-row flex-wrap items-center gap-x-4 gap-y-1")
						.child(
							SketchButton(En.bank_token_confirm_yes())
								.unavailable(waits)
								.on_press(run(Ask::Confirm(id.clone()))),
						)
						.child(choice(En.bank_token_confirm_no().into()).on_press(turn(None))),
				)
		}
		Some(Placing::New(picked)) => {
			let first = picked.is_none().then_some(En.bank_token_kind_first());
			let make = SketchButton(En.bank_token_make()).unavailable(waits.or(first));
			let more = remember_keyed(&("bank-token-kinds", &feed.id), || false);
			let pick = |kind: AccountKind| {
				let turn = turn(Some(Placing::New(Some(kind))));
				move || {
					turn();
					more.set(false);
				}
			};
			// As a new account asks it: the usual types as picture tiles, and
			// loans and the rest behind one more tap.
			let tiles = types()
				.filter(|(kind, ..)| usual(*kind))
				.map(|(kind, name, _)| {
					let (icon, hue) = calm_forms::account_kind_look(kind);
					calm_forms::choice_tile(name, icon, hue, *picked == Some(kind))
						.on_press(pick(kind))
				});
			let rarer = || types().filter(|(kind, ..)| !usual(*kind));
			let chosen = rarer().find(|(kind, ..)| *picked == Some(*kind));
			let open = more.get();
			part.child(
				View()
					.class("gap-0.5")
					.child(Text(En.bank_token_kind()).class("text-base font-semibold"))
					.child(quiet(En.bank_token_kind_why(company))),
			)
			.child(calm_forms::radio_group(
				En.bank_token_kind(),
				calm_forms::TILES,
				tiles,
			))
			.children(
				chosen
					.filter(|_| !open)
					.map(|(_, name, _)| Text(name).class("text-base font-semibold")),
			)
			.child(
				choice(
					if open {
						En.tracking_hide_kinds()
					} else {
						En.bank_token_kind_more()
					}
					.into(),
				)
				.on_press(move || more.update(|open| *open = !*open)),
			)
			.children(open.then(|| {
				calm_forms::choice_group(
					En.bank_token_kind_more(),
					rarer().map(|(kind, name, about)| {
						calm_forms::choice_detail(name, about, *picked == Some(kind))
							.on_press(pick(kind))
					}),
				)
			}))
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-x-4 gap-y-1")
					.child(match picked {
						Some(kind) => make.on_press(run(Ask::OpenAs(wire_name(*kind)))),
						None => make,
					})
					.child(choice(En.bank_token_confirm_no().into()).on_press(turn(None))),
			)
			.children(first.map(calm::disabled_reason))
		}
	}
}

/// The way to connect a bank with a token, for the list of banks.
#[derive(Clone)]
pub(super) struct Way {
	/// The companies, with where their banks are.
	pub(super) companies: String,
	/// Whether one of them reaches banks where the budget is.
	pub(super) here: bool,
}

/// The way a token can be used here, or none while that is not known and
/// where it cannot.
pub(super) fn way(ctx: &Context) -> Option<Way> {
	let entity = ctx.route.entity_id.clone();
	let country = ctx.session.budget_entity(&entity)?.country_code;
	let (offer, _) = read(
		("bank-token-offer", entity.clone()),
		&ctx.session,
		async move |client, token| client.simplefin_offer(&token, &entity).await,
	);
	let Read::Ready(offer) = offer else {
		return None;
	};
	let companies = Provider::all(&offer.hosts);
	offer.available.then(|| {
		Way {
			here: companies.iter().any(|company| company.covers(&country)),
			companies: listed(&companies),
		}
	})
}
