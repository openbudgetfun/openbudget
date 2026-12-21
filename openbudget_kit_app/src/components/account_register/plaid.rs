//! Hosted Link runs outside the app. On web the originating tab resumes
//! after navigation. Native users can finish when the browser sheet closes.
use leptoskit::prelude::*;
use openbudget_api::HostedLink;
use openbudget_api::PlaidConnection;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::Context;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::remember_keyed;
use crate::services::foreground;
use crate::services::session::Session;
use crate::services::tasks;

#[derive(Clone, Default)]
struct State {
	rows: Vec<PlaidConnection>,
	configured: Option<bool>,
	busy: bool,
	error: Option<&'static str>,
	notice: Option<&'static str>,
	confirm: Option<String>,
	continuation: Option<String>,
}

#[derive(Clone)]
enum Action {
	Load,
	Start,
	Complete(String),
	Sync(String),
	Remove(String),
}

enum ResultData {
	List(bool, Vec<PlaidConnection>),
	Link(HostedLink),
	Updated(PlaidConnection),
	Removed(String),
}

/// Whether a linked bank of this budget needs attention, shared by the bank
/// sheet and the accounts list while signed in: `None` until read.
#[derive(Clone, Copy)]
struct Health(RwSignal<Option<bool>>);

impl Health {
	fn for_budget(session: &Session, entity: &str) -> Self {
		Self(remember_keyed(
			&(session.generation(), entity, "bank-health"),
			|| None,
		))
	}

	fn note(self, rows: &[PlaidConnection]) {
		let _ = self.0.try_set(Some(rows.iter().any(needs_attention)));
	}
}

fn needs_attention(row: &PlaidConnection) -> bool {
	!matches!(row.sync_status.as_str(), "synced" | "pending")
}

/// The longest part of the server's sync problem shown: it is the bank's
/// words, and a long one says no more than its start.
const MAX_PROBLEM_CHARS: usize = 160;

#[cfg(test)]
thread_local! {
	/// The accounts list's own read of bank connections. Screens tested
	/// against the strict stub server answer each read in turn, so only the
	/// tests of the banner switch it on.
	pub(crate) static TEST_BANK_HEALTH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn health_reads() -> bool {
	#[cfg(test)]
	return TEST_BANK_HEALTH.get();
	#[cfg(not(test))]
	true
}

/// A line over the accounts list when a linked bank's last sync failed,
/// opening the bank sheet. Read once per budget while signed in, and again
/// when the person comes back to the app; nothing is shown while the read
/// is out or when it fails.
pub(super) fn attention(ctx: &Context) -> Option<Element> {
	let health = Health::for_budget(&ctx.session, &ctx.route.entity_id);
	let back = foreground::came_back(&(
		ctx.session.generation(),
		&ctx.route.entity_id,
		"bank-health",
	));
	if health_reads() && (back || health.0.get_untracked().is_none()) {
		// Marked read before it goes out, so a rebuild sends no second one.
		if health.0.get_untracked().is_none() {
			health.0.set(Some(false));
		}
		let session = ctx.session.clone();
		let generation = session.generation();
		let entity = ctx.route.entity_id.clone();
		tasks::spawn(async move {
			let rows = session
				.request(move |client, token| {
					let entity = entity.clone();
					async move { client.plaid_list_connections(&token, &entity).await }
				})
				.await;
			if let Ok(rows) = rows
				&& session.generation() == generation
			{
				health.note(&rows);
			}
		});
	}
	if health.0.get() != Some(true) {
		return None;
	}
	let nav = ctx.navigation.clone();
	let route = ctx.route.clone().with_sheet("banks");
	Some(
		View()
			.test_id("bank-attention")
			.class("w-full flex-row flex-wrap items-center justify-between gap-x-4 gap-y-2.5 rounded-xl border-2 px-4 py-3")
			.class(crate::theme::BORDER_SUN_PEN)
			.class(crate::theme::BG_SUN_WASH)
			.child(Text(En.bank_link_banner()).class("min-w-0 flex-1 basis-[16rem] text-base"))
			.child(
				calm::action(En.bank_link_banner_open())
					.on_press(move || nav.navigate(route.clone())),
			),
	)
}

pub(super) fn entry(ctx: &Context) -> Element {
	let nav = ctx.navigation.clone();
	let route = ctx.route.clone().with_sheet("banks");
	calm::action(En.plaid_manage()).on_press(move || nav.navigate(route.clone()))
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
fn storage() -> Option<web_sys::Storage> {
	web_sys::window()?.session_storage().ok().flatten()
}

// A native browser can outlive the sheet that launched it. Keep pending
// continuations scoped to the session and clear them on sign-out.
#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
#[derive(Clone, Default)]
struct Pending(std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>);

#[cfg(all(
	any(test, feature = "ios", feature = "android"),
	not(all(target_arch = "wasm32", feature = "web"))
))]
pub(super) fn has_continuation(session: &Session) -> bool {
	session
		.slot::<Pending>()
		.0
		.lock()
		.map_or(true, |tickets| !tickets.is_empty())
}

#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
impl crate::services::session::SessionSlot for Pending {
	fn on_sign_out(&self) {
		if let Ok(mut tickets) = self.0.lock() {
			tickets.clear();
		}
	}
}

fn continuation(_session: &Session, entity: &str) -> Option<String> {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	return storage()?
		.get_item(&format!("bank-link-{entity}"))
		.ok()
		.flatten();
	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	{
		_session
			.slot::<Pending>()
			.0
			.lock()
			.ok()?
			.get(entity)
			.cloned()
	}
}

fn persist(_session: &Session, entity: &str, token: Option<&str>) -> bool {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	{
		let Some(store) = storage() else { return false };
		let key = format!("bank-link-{entity}");
		match token {
			Some(t) => store.set_item(&key, t),
			None => store.remove_item(&key),
		}
		.is_ok()
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	{
		let pending = _session.slot::<Pending>();
		let Ok(mut tickets) = pending.0.lock() else {
			return false;
		};
		if let Some(value) = token {
			tickets.insert(entity.into(), value.into());
		} else {
			tickets.remove(entity);
		}
		true
	}
}

// Use the system browser for regular Hosted Link. Mobile embedded Link
// requires separately registered Universal Links / Android App Links.
#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
async fn open_hosted(url: &str) -> Result<(), ()> {
	use leptoskit_plugin_linking::Link;
	use leptoskit_plugin_linking::guest::Linking;
	let link = Link::parse(url).map_err(|_| ())?;
	Linking::new()
		.map_err(|_| ())?
		.open(&link)
		.await
		.map_err(|_| ())
}

#[cfg(not(all(target_arch = "wasm32", feature = "native", not(feature = "web"))))]
use crate::receipt_entry::open_link as open_hosted;

pub(super) fn return_message() -> Element {
	calm::empty(En.plaid_missing(), None)
}

fn run(ctx: &Context, state: RwSignal<State>, health: Health, action: Action) {
	if state.get_untracked().busy {
		return;
	}
	state.update(|s| {
		s.busy = true;
		s.confirm = None;
		s.error = None;
		s.notice = None;
	});
	let ctx = ctx.clone();
	let generation = ctx.session.generation();
	let entity = ctx.route.entity_id.clone();
	tasks::spawn(async move {
		let result = ctx
			.session
			.request(|client, token| {
				let entity = entity.clone();
				let action = action.clone();
				async move {
					Ok(match action {
						Action::Load => ResultData::List(
							client.plaid_configured(&token, &entity).await?,
							client.plaid_list_connections(&token, &entity).await?,
						),
						Action::Start => {
							ResultData::Link(client.plaid_create_link_token(&token, &entity).await?)
						}
						Action::Complete(ticket) => ResultData::Updated(
							client.plaid_complete_link(&token, &entity, &ticket).await?,
						),
						Action::Sync(id) => {
							ResultData::Updated(client.plaid_sync_connection(&token, &id).await?)
						}
						Action::Remove(id) => {
							client.plaid_remove_connection(&token, &id).await?;
							ResultData::Removed(id)
						}
					})
				}
			})
			.await;
		if ctx.session.generation() != generation {
			return;
		}
		let Some(mut next) = state.try_get_untracked() else {
			return;
		};
		next.busy = false;
		match result {
			Ok(ResultData::List(configured, rows)) => {
				next.configured = Some(configured);
				next.rows = rows;
				if configured && ctx.route.sheet.as_deref() == Some("bank-return") {
					if let Some(ticket) = next.continuation.clone() {
						let _ = state.try_set(next);
						run(&ctx, state, health, Action::Complete(ticket));
						return;
					}
					next.notice = Some(En.plaid_missing());
				} else if next.continuation.is_some() {
					next.notice = Some(En.plaid_return());
				}
			}
			Ok(ResultData::Link(link)) => {
				if persist(&ctx.session, &entity, Some(&link.continuation))
					&& open_hosted(&link.hosted_link_url).await.is_ok()
				{
					next.continuation = Some(link.continuation);
					next.notice = Some(En.plaid_return());
				} else {
					persist(&ctx.session, &entity, None);
					next.continuation = None;
					next.error = Some(En.plaid_failed());
				}
			}
			Ok(ResultData::Updated(row)) => {
				if matches!(action, Action::Complete(_)) {
					persist(&ctx.session, &entity, None);
					next.continuation = None;
					next.notice = Some(En.plaid_done());
				} else {
					next.notice = Some(En.plaid_updated());
				}
				next.rows.retain(|r| r.id != row.id);
				next.rows.push(row);
				ctx.accounts.refresh(&ctx.session, &entity);
			}
			Ok(ResultData::Removed(id)) => {
				next.rows.retain(|r| r.id != id);
				next.notice = Some(En.plaid_removed());
				ctx.accounts.refresh(&ctx.session, &entity);
			}
			Err(_) => {
				if let Action::Sync(id) = &action
					&& let Some(row) = next.rows.iter_mut().find(|r| &r.id == id)
				{
					row.sync_status = "failed".into();
				}
				next.error = Some(if matches!(action, Action::Complete(_)) {
					En.plaid_incomplete()
				} else {
					En.plaid_failed()
				});
			}
		}
		if next.configured == Some(true) {
			health.note(&next.rows);
		}
		let _ = state.try_set(next);
	});
}

pub(super) fn sheet(ctx: &Context) -> Element {
	let key = (
		ctx.session.generation(),
		&ctx.route.entity_id,
		&ctx.route.sheet,
		"plaid",
	);
	let health = Health::for_budget(&ctx.session, &ctx.route.entity_id);
	let state = remember_keyed(&key, || State {
		continuation: continuation(&ctx.session, &ctx.route.entity_id),
		..State::default()
	});
	remember_keyed(&key, || {
		run(ctx, state, health, Action::Load);
		true
	});
	// Back from the bank's page or another app: the connections may have
	// changed there. A finished link is still completed by Finish linking.
	if foreground::came_back(&key) && !state.get_untracked().busy {
		run(ctx, state, health, Action::Load);
	}
	let shown = state.get();
	let busy = shown.busy.then_some(En.plaid_busy());
	let button = |label: &'static str, action: Action| {
		let ctx = ctx.clone();
		calm::action(label)
			.unavailable(busy)
			.on_press(move || run(&ctx, state, health, action.clone()))
	};
	let close = ctx.clone();
	let mut body = View()
		.class("gap-3")
		.child(
			View()
				.class("flex-row items-center justify-between")
				.child(calm::sheet_title(En.plaid_title()))
				.child(
					ledger_layout::icon_button(En.plaid_close(), Icon::Close)
						.on_press(move || close.close_sheet()),
				),
		)
		.children(busy.map(calm::status))
		.children(shown.error.map(Alert))
		.children(shown.notice.map(calm::status));
	match shown.configured {
		None if !shown.busy => body = body.child(button(En.plaid_retry(), Action::Load)),
		Some(false) => body = body.child(Text(En.plaid_not_configured())),
		Some(true) => {
			let start = ctx.clone();
			body = body.child(Text(En.plaid_intro())).child(
				SketchPrimary(En.plaid_start())
					.unavailable(busy)
					.on_press(move || run(&start, state, health, Action::Start)),
			);
			if let Some(ticket) = shown.continuation {
				body = body.child(button(En.plaid_finish(), Action::Complete(ticket)));
			}
			if shown.rows.is_empty() {
				body = body.child(Text(En.plaid_empty()));
			}
		}
		_ => {}
	}
	for row in shown.rows {
		let status = match row.sync_status.as_str() {
			"synced" => En.plaid_synced(),
			"pending" => En.plaid_pending(),
			_ => En.plaid_attention(),
		};
		let attention = needs_attention(&row);
		let problem = row.last_sync_error.clone();
		let mut bank = View()
			.class("gap-1")
			.child(
				Text(
					row.institution_name
						.unwrap_or_else(|| En.plaid_bank().into()),
				)
				.class("text-base font-semibold"),
			)
			.child(Text(status));
		if let Some(date) = row.last_synced_at.as_deref().and_then(|d| d.get(..10)) {
			bank = bank.child(Text(date.to_owned()));
		}
		if attention
			&& let Some(problem) = problem
				.as_deref()
				.map(str::trim)
				.filter(|problem| !problem.is_empty())
		{
			let problem: String = problem.chars().take(MAX_PROBLEM_CHARS).collect();
			bank = bank.child(Text(En.bank_link_last_error(&problem)));
		}
		if attention && shown.configured == Some(true) {
			// PARITY-SEAM: the server's createLinkToken has no update mode
			// (no access token for an existing item), so a bank that needs a
			// fresh sign-in cannot be re-linked in place; a second link
			// would make a second connection. Until it has one, the sheet
			// says how to clear it and offers Sync now.
			bank = bank.child(Text(En.bank_link_fix_hint()));
		}
		if shown.configured == Some(true) {
			let id = row.id;
			let actions = if shown.confirm.as_ref() == Some(&id) {
				View()
					.class("gap-1")
					.child(Text(En.plaid_confirm()))
					.child(button(En.plaid_yes(), Action::Remove(id)))
					.child(
						calm::action(En.plaid_keep())
							.on_press(move || state.update(|s| s.confirm = None)),
					)
			} else {
				View()
					.class("flex-row flex-wrap gap-2")
					.child(button(En.plaid_sync(), Action::Sync(id.clone())))
					.child(
						calm::action(En.plaid_remove())
							.unavailable(busy)
							.on_press(move || state.update(|s| s.confirm = Some(id.clone()))),
					)
			};
			bank = bank.child(actions);
		}
		body = body.child(bank);
	}
	let back = ctx.clone();
	ledger_layout::sheet(
		En.plaid_title(),
		"bank-connections",
		ledger_layout::Form::Fit,
		ledger_layout::pane(body),
		move || back.close_sheet(),
	)
}

#[cfg(test)]
mod tests;
