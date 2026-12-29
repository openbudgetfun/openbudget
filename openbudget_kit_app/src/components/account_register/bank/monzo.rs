//! Connecting a person's own Monzo: the developer client they make for it,
//! the trip to Monzo's page, the approval in the Monzo app, and then the
//! transactions as they arrive.
//!
//! The client's secret is typed here once. It is sent, forgotten, and never
//! drawn back.

use leptoskit::reactive::UpdateUntracked as _;
use openbudget_api::MonzoConnection;
use openbudget_api::MonzoOffer;
use openbudget_api::MonzoStatus;

use super::*;
use crate::components::account_register::entry::field;
use crate::components::account_register::entry::labeled;
use crate::components::sketch::SketchPrimary;
use crate::receipt_entry::open_link;
use crate::theme::BG_MIST_2;

const DEVELOPERS: &str = "https://developers.monzo.com/";

#[derive(Clone, Default)]
struct Setup {
	offer: Option<MonzoOffer>,
	/// Which reading of it is the current one: a later one takes over.
	turn: u64,
	/// The person's own connection in this budget, or anyone's.
	connection: Option<MonzoConnection>,
	failed: bool,
	client: String,
	secret: String,
	/// Whether to ask for a client though one is kept, or though someone
	/// else's Monzo is connected.
	other: bool,
	busy: bool,
	copied: bool,
	problem: Option<&'static str>,
}

impl Setup {
	/// The connection to show, unless the person is replacing its client.
	fn shown(&self) -> Option<&MonzoConnection> {
		self.connection.as_ref().filter(|_| !self.other)
	}

	/// Whether the next step is Monzo's, or the person's somewhere else.
	fn waits(&self) -> bool {
		self.shown().is_some_and(|c| match c.status {
			MonzoStatus::New => c.mine,
			MonzoStatus::Approving | MonzoStatus::Reading => true,
			MonzoStatus::Linked | MonzoStatus::Ended => false,
		})
	}
}

/// Keeps a page that waits on Monzo up to date until it is left.
#[cfg(target_arch = "wasm32")]
async fn pause() -> bool {
	#[cfg(any(feature = "web", feature = "native"))]
	return live::wait(2).await;
	#[cfg(not(any(feature = "web", feature = "native")))]
	false
}

#[cfg(not(target_arch = "wasm32"))]
async fn pause() -> bool {
	#[cfg(test)]
	tokio::time::sleep(std::time::Duration::from_millis(5)).await;
	cfg!(test)
}

pub(in crate::components::account_register) fn sheet(
	ctx: &Context,
	accounts: &[Account],
) -> Element {
	let key = (ctx.session.generation(), &ctx.route.entity_id, "monzo");
	let setup = remember_keyed(&key, Setup::default);
	let banks = Banks::of(ctx);
	remember_keyed(&(&key, foreground::returns_seen()), || {
		follow(ctx, setup, banks);
		true
	});
	let state = setup.get();
	let again = state
		.connection
		.as_ref()
		.is_some_and(|c| c.partial || approved_before(c));
	let title = if again {
		En.monzo_title_again()
	} else {
		En.monzo_title()
	};
	let close = ctx.clone();
	let close_button = ctx.clone();
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(calm::sheet_title(title))
		.child(
			ledger_layout::icon_button(En.monzo_close(), Icon::Close)
				.on_press(move || close_button.close_sheet()),
		);
	let body = View()
		.class("gap-4")
		.child(content(ctx, setup, &state, banks, accounts));
	ledger_layout::sheet(
		title,
		"monzo-sheet",
		ledger_layout::Form::Full,
		ledger_layout::Parts::new(ledger_layout::pane(body)).header(header),
		move || close.close_sheet(),
	)
}

/// Whether access that ended had been approved in the Monzo app once.
fn approved_before(connection: &MonzoConnection) -> bool {
	connection.status == MonzoStatus::Ended && connection.last_synced_at.is_some()
}

/// Reads where the connection stands, and goes on reading while the next
/// step is Monzo's or the person's in the Monzo app.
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
							_ => Some(client.monzo_offer(&token, &entity).await?),
						};
						Ok((offer, client.monzo_connections(&token, &entity).await?))
					}
				})
				.await;
			// The sheet has closed, or a later reading took over.
			let current = setup.try_with_untracked(|state| state.turn) == Some(turn);
			if ctx.session.generation() != generation || !current {
				return;
			}
			if let Ok((offer, rows)) = result {
				let connection = rows.iter().find(|row| row.mine).or(rows.first()).cloned();
				let arrived = connection
					.as_ref()
					.is_some_and(|c| c.status == MonzoStatus::Linked);
				let news =
					setup.try_with_untracked(|state| state.connection != connection) == Some(true);
				let _ = setup.try_update(|state| {
					state.failed = false;
					state.offer = offer.or(state.offer.take());
					state.connection = connection;
				});
				if arrived && news {
					banks.load(&ctx);
					ctx.accounts.refresh(&ctx.session, &entity);
				}
			} else {
				let _ = setup.try_update(|state| state.failed = state.offer.is_none());
			}
			if setup.try_with_untracked(Setup::waits) != Some(true) || !pause().await {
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
	let Some(offer) = &state.offer else {
		return if state.failed {
			let ctx = ctx.clone();
			calm::error_retry(En.monzo_error(), move || {
				setup.update(|state| state.failed = false);
				follow(&ctx, setup, banks);
			})
		} else {
			calm::status(En.monzo_loading())
		};
	};
	let shown = state.shown();
	match (shown, shown.map(|c| c.status)) {
		(_, Some(MonzoStatus::Approving)) => View()
			.class("gap-2")
			.child(calm::section_heading(En.monzo_approve()))
			.child(Text(En.monzo_approve_about()).class("text-base"))
			.child(calm::status(En.monzo_reading(0))),
		(Some(connection), Some(MonzoStatus::Reading)) => {
			calm::status(En.monzo_reading(connection.transactions)).test_id("monzo-count")
		}
		(Some(connection), Some(MonzoStatus::Linked)) => {
			done(ctx, setup, state, connection, banks, accounts)
		}
		_ if !offer.available => Text(En.monzo_unavailable()).class("text-base"),
		(Some(connection), Some(status)) if connection.mine => View()
			.class("gap-3")
			.child(match status {
				MonzoStatus::New => calm::status(En.monzo_away()),
				_ if approved_before(connection) => Text(En.monzo_again()).class("text-base"),
				_ => Text(En.monzo_not_approved()).class("text-base"),
			})
			.children(state.problem.map(Alert))
			.child(open_button(ctx, setup, banks, state))
			.child(
				calm::action(En.monzo_other_client())
					.class("self-start")
					.on_press(move || setup.update(|state| state.other = true)),
			),
		_ => steps(ctx, setup, banks, state, offer),
	}
}

/// One numbered step, with everything it needs beneath its name.
fn step(number: usize, title: &'static str, parts: impl IntoIterator<Item = Element>) -> Element {
	let (fill, ink) = crate::theme::MINT.badge();
	View()
		.role(leptoskit::native::Role::ListItem)
		.class("min-w-0 flex-row items-start gap-3")
		.child(
			View()
				.class("size-8 shrink-0 items-center justify-center rounded-[16px]")
				.class(leptoskit_skribble::ink::tone_class("bg", fill))
				.child(
					Text(number.to_string())
						.class("text-base font-bold")
						.class(leptoskit_skribble::ink::tone_class("text", ink)),
				),
		)
		.child(
			View()
				.class("min-w-0 flex-1 gap-2")
				.child(Text(title).class("text-base font-bold"))
				.children(parts),
		)
}

fn how(text: &'static str) -> Element {
	Text(text).class("text-base")
}

/// What shows that a step worked.
fn seen(text: &'static str) -> Element {
	View()
		.class("flex-row items-start gap-2")
		.child(Icon::Check.draw("mt-0.5 size-5 shrink-0", crate::theme::MINT.pen))
		.child(Text(text).class("min-w-0 flex-1 text-base"))
}

/// Monzo's own form, as it is filled in: the name of each box, then what
/// goes in it.
fn filled_in(setup: RwSignal<Setup>, state: &Setup, address: &str) -> Element {
	let words = |text: &'static str| Text(text).class("text-base font-semibold");
	let rows = [
		(En.monzo_field_name(), words(En.monzo_field_name_value())),
		(
			En.monzo_field_logo(),
			Text(En.monzo_field_logo_value()).class("text-base"),
		),
		(
			En.monzo_field_redirect(),
			View()
				.class("gap-1")
				.child(
					// Small enough to stay on one line on a phone.
					Text(address.to_owned())
						.test_id("monzo-redirect")
						.class("text-sm font-semibold"),
				)
				.children(copy(setup, state, address)),
		),
		(
			En.monzo_field_description(),
			words(En.monzo_field_description_value()),
		),
		(
			En.monzo_field_confidentiality(),
			words(En.monzo_field_confidentiality_value()),
		),
	];
	let last = rows.len() - 1;
	let row = |(index, (name, value)): (usize, (&'static str, Element))| {
		View()
			.class("relative min-h-11 flex-row flex-wrap items-center gap-x-3 py-1.5")
			.children((index < last).then(|| calm::row_rule(calm::Rule::Light)))
			.child(Text(name).class("w-32 shrink-0 text-sm").class(TEXT_INK_2))
			.child(value.class("min-w-0 flex-1 basis-[12rem]"))
	};
	View()
		.class("min-w-0 rounded-md px-3 py-1")
		.class(BG_MIST_2)
		.children(rows.into_iter().enumerate().map(row))
}

/// Copies the address and says so, where the host gives the app a
/// clipboard. Elsewhere it can be selected.
fn copy(setup: RwSignal<Setup>, state: &Setup, address: &str) -> Option<Element> {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	{
		let address = address.to_owned();
		let label = if state.copied {
			En.monzo_copied()
		} else {
			En.monzo_copy()
		};
		Some(calm::action(label).class("self-start").on_press(move || {
			crate::components::intake::copy_text(&address);
			setup.update(|state| state.copied = true);
		}))
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	{
		let _ = (setup, state.copied, address);
		None
	}
}

/// Opens Monzo's developer site beside these steps, which the person goes
/// back and forth between.
fn open_developers() {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	if let Some(window) = web_sys::window() {
		let _ = window.open_with_url_and_target_and_features(DEVELOPERS, "_blank", "noopener");
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	tasks::spawn(async {
		let _ = open_link(DEVELOPERS).await;
	});
}

/// Everything there is to do, in order, for someone who has never seen a
/// developer page. `docs/connect/monzo.md` says the same.
fn steps(
	ctx: &Context,
	setup: RwSignal<Setup>,
	banks: Banks,
	state: &Setup,
	offer: &MonzoOffer,
) -> Element {
	let waits = state.busy.then_some(En.monzo_opening());
	let submit = ctx.clone();
	let secret = PasswordInput()
		.aria_label(En.monzo_secret())
		.autocomplete("off")
		.placeholder(En.monzo_secret_hint())
		.value(state.secret.clone())
		.class("w-full min-w-0 min-h-11 min-[900px]:min-h-8 rounded-md border px-2 text-sm")
		.class(crate::theme::BORDER_CONTROL)
		.class(crate::theme::BG_PAPER)
		.unavailable(waits)
		.on_change(move |text| setup.update(|state| state.secret = text.to_owned()));
	View()
		.class("gap-5")
		.child(
			View()
				.class("gap-1")
				.child(how(En.monzo_intro()))
				.child(Text(En.monzo_free()).class("text-base font-semibold")),
		)
		.child(
			View()
				.role(leptoskit::native::Role::List)
				.class("gap-6")
				.child(step(
					1,
					En.monzo_step_sign_in(),
					[
						calm::forward_action(En.monzo_open_developers())
							.role(leptoskit::native::Role::Link)
							.class("self-start")
							.on_press(open_developers),
						how(En.monzo_sign_in_how()),
						how(En.monzo_sign_in_approve()),
						seen(En.monzo_sign_in_seen()),
					],
				))
				.child(step(
					2,
					En.monzo_step_client(),
					[
						how(En.monzo_client_how()),
						filled_in(setup, state, &offer.redirect_url),
						how(En.monzo_client_submit()),
						seen(En.monzo_client_seen()),
						Text(En.monzo_client_missing())
							.class("text-sm")
							.class(TEXT_INK_2),
					],
				))
				.child(step(
					3,
					En.monzo_step_keys(),
					[
						how(En.monzo_keys_how()),
						labeled(
							En.monzo_client_id(),
							field(En.monzo_client_id(), &state.client)
								.unavailable(waits)
								.on_change(move |text| {
									setup.update(|state| state.client = text.to_owned())
								}),
						),
						labeled(
							En.monzo_secret(),
							crate::components::calm_forms::submits(secret, move || {
								begin(&submit, setup, banks)
							}),
						),
						Text(En.monzo_keys_kept())
							.class("text-sm")
							.class(TEXT_INK_2),
					],
				))
				.child(step(
					4,
					En.monzo_step_open(),
					[
						how(En.monzo_open_how()),
						View()
							.class("gap-2")
							.children(state.problem.map(Alert))
							.child(open_button(ctx, setup, banks, state)),
					],
				))
				.child(step(
					5,
					En.monzo_step_approve(),
					[how(En.monzo_approve_how()), seen(En.monzo_approve_seen())],
				)),
		)
}

fn open_button(ctx: &Context, setup: RwSignal<Setup>, banks: Banks, state: &Setup) -> Element {
	let ctx = ctx.clone();
	SketchPrimary(En.monzo_open())
		.unavailable(state.busy.then_some(En.monzo_opening()))
		.on_press(move || begin(&ctx, setup, banks))
}

/// Keeps the client, then opens Monzo's page. The secret is forgotten here
/// as soon as it is sent.
fn begin(ctx: &Context, setup: RwSignal<Setup>, banks: Banks) {
	let state = setup.get_untracked();
	if state.busy {
		return;
	}
	let kept = state
		.connection
		.as_ref()
		.filter(|c| c.mine && !state.other)
		.map(|c| c.id.clone());
	let (client, secret) = (
		state.client.trim().to_owned(),
		state.secret.trim().to_owned(),
	);
	if kept.is_none() && (client.is_empty() || secret.is_empty()) {
		setup.update(|state| state.problem = Some(En.monzo_missing()));
		return;
	}
	setup.update(|state| {
		state.busy = true;
		state.problem = None;
	});
	let ctx = ctx.clone();
	let generation = ctx.session.generation();
	let connection = state.connection.filter(|c| c.mine).map(|c| c.id);
	tasks::spawn(async move {
		let entity = ctx.route.entity_id.clone();
		let account = ctx.route.initial_account_id.clone();
		let result = ctx
			.session
			.request_once(generation, |api, token| async move {
				match kept {
					Some(kept) => api.monzo_reconnect(&token, &entity, &kept).await,
					None => {
						api.monzo_start(
							&token,
							&entity,
							&client,
							&secret,
							account.as_deref(),
							connection.as_deref(),
						)
						.await
					}
				}
			})
			.await;
		if ctx.session.generation() != generation {
			return;
		}
		let problem = match result {
			Ok(sign_in) => open_link(&sign_in.url)
				.await
				.err()
				.map(|()| En.monzo_failed()),
			Err(error) if crate::components::tax::exception(&error).is_some() => {
				Some(En.monzo_refused())
			}
			Err(_) => Some(En.monzo_failed()),
		};
		let _ = setup.try_update(|state| {
			state.busy = false;
			state.problem = problem;
			if problem.is_none() {
				state.other = false;
				state.client.clear();
				state.secret.clear();
			}
		});
		// Where Monzo's page opens over this one, the sheet moves on by
		// itself once it is done.
		if problem.is_none() && setup.try_get_untracked().is_some() {
			follow(&ctx, setup, banks);
		}
	});
}

fn done(
	ctx: &Context,
	setup: RwSignal<Setup>,
	state: &Setup,
	connection: &MonzoConnection,
	banks: Banks,
	accounts: &[Account],
) -> Element {
	let shared = banks.0.get();
	let feeds = shared
		.feeds
		.iter()
		.flatten()
		.filter(|feed| feed.connection_id.as_ref() == Some(&connection.id))
		.cloned()
		.collect::<Vec<_>>();
	let open = feeds
		.iter()
		.filter(|feed| unplaced(feed))
		.collect::<Vec<_>>();
	let mut body = View()
		.class("gap-4")
		.child(
			View()
				.class("gap-1")
				.child(
					Status(En.monzo_done(connection.transactions)).class("text-base font-semibold"),
				)
				.child(Text(En.monzo_done_about()).class("text-base")),
		)
		.children(shared.problem.map(Alert));
	if !connection.mine && state.offer.as_ref().is_some_and(|offer| offer.available) {
		body = body.child(
			View()
				.class("gap-2")
				.child(Text(En.monzo_theirs()).class("text-base"))
				.child(
					calm::action(En.monzo_own_too())
						.class("self-start")
						.on_press(move || setup.update(|state| state.other = true)),
				),
		);
	}
	if connection.partial && connection.mine {
		body = body.child(
			View()
				.class("gap-2")
				.child(Text(En.monzo_partial()).class("text-base"))
				.children(state.problem.map(Alert))
				.child(open_button(ctx, setup, banks, state)),
		);
	}
	for feed in &open {
		body = body.child(place(ctx, banks, accounts, feed, shared.busy));
	}
	if open.is_empty() {
		let (nav, route) = (
			ctx.navigation.clone(),
			destination(ctx, feeds.iter().find(|f| f.account_id.is_some())),
		);
		body = body.child(
			SketchPrimary(En.monzo_see_account()).on_press(move || nav.replace(route.clone())),
		);
	}
	body
}
