//! Totals and conversions come from the same server snapshot.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::NetWorthView;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::balances::named_amount;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::remember_keyed;
use crate::services::session::Session;
use crate::services::tasks;

#[derive(Clone)]
pub(crate) enum Read<T> {
	Loading,
	Failed,
	Ready(T),
}

/// Each optional panel owns its failure and retry independently of the page.
#[track_caller]
pub(crate) fn read<T: Clone + Send + Sync + 'static>(
	key: impl std::hash::Hash,
	session: &Session,
	load: impl AsyncFn(openbudget_api::Client, String) -> Result<T, openbudget_api::Error> + 'static,
) -> (Read<T>, RwSignal<u32>) {
	read_at(key, session, (), load)
}

#[track_caller]
pub(super) fn read_at<T: Clone + Send + Sync + 'static>(
	key: impl std::hash::Hash,
	session: &Session,
	revision: impl std::hash::Hash,
	load: impl AsyncFn(openbudget_api::Client, String) -> Result<T, openbudget_api::Error> + 'static,
) -> (Read<T>, RwSignal<u32>) {
	let key = (session.generation(), key);
	let retry = remember_keyed(&key, || 0u32);
	let attempt = (key, retry.get());
	let state = remember_keyed(&attempt, || Read::Loading);
	let session = session.clone();
	let current = remember_keyed(&(&attempt, &revision), || ());
	remember_keyed(&(&attempt, revision), move || {
		tasks::spawn(async move {
			let result = session.request(|client, token| load(client, token)).await;
			if current.try_get_untracked().is_none() {
				return;
			}
			let _ = state.try_set(match result {
				Ok(value) => Read::Ready(value),
				Err(_) if matches!(state.get_untracked(), Read::Ready(_)) => return,
				Err(_) => Read::Failed,
			});
		});
		true
	});
	(state.get(), retry)
}

pub(crate) fn warnings(view: &NetWorthView) -> Vec<String> {
	let mut lines = vec![];
	if !view.is_complete {
		lines.push(En.worth_partial().to_owned());
	}
	if !view.missing_currency_codes.is_empty() {
		lines.push(format!(
			"{} · {}",
			En.worth_missing(),
			view.missing_currency_codes.join(", ")
		));
	}
	if view.has_stale_rates {
		lines.push(En.worth_stale().to_owned());
	}
	lines
}

pub(crate) fn summary(view: &NetWorthView, title: &str) -> Element {
	summary_in(view, title, false)
}

/// The summary, with bare symbols when `plain`: every budget is in the
/// figure's currency and nothing is left unconverted, so a code adds nothing.
fn summary_in(view: &NetWorthView, title: &str, plain: bool) -> Element {
	let code = &view.currency_code;
	let named_amount = |minor: i64, code: &str| {
		if plain {
			crate::components::balances::budget_amount(minor, code)
		} else {
			named_amount(minor, code)
		}
	};
	// "Liabilities" already says the money is owed, so a plain figure drops
	// its minus sign rather than say it twice.
	let owed = if plain {
		view.liabilities_minor.saturating_abs()
	} else {
		view.liabilities_minor
	};
	View()
		.class("gap-1")
		.child(calm::section_heading(title))
		.child(
			Text(named_amount(view.net_worth_minor, code))
				.class(crate::theme::FIGURES)
				.class("text-2xl font-bold"),
		)
		.child(Text(format!(
			"{} {} · {} {}",
			En.worth_assets(),
			named_amount(view.assets_minor, code),
			En.worth_debts(),
			named_amount(owed, code)
		)))
		.children(
			warnings(view)
				.into_iter()
				.map(|line| Text(line).role(Role::Alert)),
		)
}

/// One bar split between what is held and what is owed, in twentieths.
fn held_and_owed(view: &NetWorthView) -> Element {
	use leptoskit_skribble::ink::tone_class;
	const WIDTHS: [&str; 21] = [
		"w-0", "w-[5%]", "w-[10%]", "w-[15%]", "w-[20%]", "w-[25%]", "w-[30%]", "w-[35%]", "w-[40%]",
		"w-[45%]", "w-[50%]", "w-[55%]", "w-[60%]", "w-[65%]", "w-[70%]", "w-[75%]", "w-[80%]",
		"w-[85%]", "w-[90%]", "w-[95%]", "w-full",
	];
	let held = view.assets_minor.max(0);
	let owed = view.liabilities_minor.saturating_abs();
	let all = held.saturating_add(owed);
	let held_step = if all <= 0 { 20 } else { (held * 20 / all) as usize };
	View()
		.aria_hidden(true)
		.class("h-3 w-full max-w-[40rem] flex-row overflow-hidden rounded-sm")
		.child(
			View()
				.class("h-full")
				.class(WIDTHS[held_step])
				.class(tone_class("bg", crate::theme::MINT.pen)),
		)
		.child(
			View()
				.class("h-full flex-1")
				.class(tone_class("bg", crate::theme::CORAL.pen)),
		)
}

/// Which budgets the combined figure counts, so one left out in net worth
/// settings is not mistaken for missing money.
fn counted(view: &NetWorthView) -> Element {
	let names = view
		.entities
		.iter()
		.map(|e| e.name.as_str())
		.collect::<Vec<_>>()
		.join(" · ");
	Text(En.worth_counts(&names))
		.class("w-full text-sm")
		.class(crate::theme::TEXT_INK_2)
}

pub(super) fn combined(
	session: &Session,
	revision: impl std::hash::Hash,
	one_currency: Option<String>,
) -> Element {
	let (state, retry) = read_at("combined", session, revision, async |client, token| {
		client.report_net_worth(&token, None, None, None).await
	});
	match state {
		Read::Loading => Text(En.worth_loading()),
		Read::Failed => calm::error_retry(En.worth_error(), move || retry.update(|n| *n += 1)),
		Read::Ready(view) => {
			let plain = one_currency.as_deref() == Some(view.currency_code.as_str())
				&& view.missing_currency_codes.is_empty();
			// A figure that counts one budget is that budget's, not a combined one.
			let title = if view.entities.len() == 1 {
				En.worth_title()
			} else {
				En.worth_combined()
			};
			// On a wide budgets page the figure gets a card of its own, with
			// what is held set against what is owed.
			if !crate::navigation::full_sidebar_width() {
				return summary_in(&view, title, plain).child(counted(&view));
			}
			// The figure on the left, and on the right what it is made of.
			crate::components::sketch::sticker(
				crate::theme::SKY,
				37,
				View()
					.class("w-full flex-row items-center gap-8 px-5 py-4")
					.child(summary_in(&view, title, plain).class("flex-1"))
					.child(
						View()
							.class("flex-1 gap-2")
							.child(held_and_owed(&view))
							.child(counted(&view)),
					),
			)
		}
	}
}

pub(crate) fn settings(session: &Session, id: &str) -> Element {
	let open = remember_keyed(&(session.generation(), id), || false);
	let toggle = calm::action(if open.get() {
		En.worth_close()
	} else {
		En.worth_options()
	})
	.on_press(move || open.update(|v| *v = !*v));
	if !open.get() {
		return toggle;
	}
	View()
		.class("gap-2")
		.child(toggle)
		.child(currency(session))
		.child(inclusion(session, id))
}

fn currency(session: &Session) -> Element {
	let (state, retry) = read("reporting-code", session, async |client, token| {
		client.reporting_settings(&token).await
	});
	let saved = match state {
		Read::Loading => return Text(En.worth_loading()),
		Read::Failed => {
			return calm::error_retry(En.worth_read_error(), move || retry.update(|n| *n += 1));
		}
		Read::Ready(row) => row.reporting_currency_code,
	};
	let key = (session.generation(), &saved);
	let draft = remember_keyed(&key, || saved.clone());
	let failed = remember_keyed(&key, || false);
	let saving = remember_keyed(&key, || false);
	let code = openbudget_money::normalize_currency_code(&draft.get());
	let valid = openbudget_money::currency_for_code(&code).is_some();
	let session = session.clone();
	View()
		.class("gap-1")
		.child(Text(format!("{} · {saved}", En.worth_code())).class("text-base font-semibold"))
		.child(
			TextInput()
				.aria_label(En.worth_code())
				.value(draft.get())
				.on_change(move |s| {
					failed.set(false);
					draft.set(s.to_owned())
				}),
		)
		.children((!valid).then(|| Text(En.worth_invalid())))
		.children(
			failed
				.get()
				.then(|| Text(En.worth_failed()).role(Role::Alert)),
		)
		.child(
			calm::action(En.worth_save())
				.unavailable(saving.get().then_some(En.worth_saving()))
				.enabled(valid && saved != code && !saving.get())
				.on_press(move || {
					if saving.get_untracked() {
						return;
					}
					let (session, code) = (session.clone(), code.clone());
					saving.set(true);
					tasks::spawn(async move {
						let result = session
							.request(|client, token| {
								let code = code.clone();
								async move { client.update_reporting_currency(&token, &code).await }
							})
							.await;
						if result.is_ok_and(|row| row.reporting_currency_code == code) {
							let _ = retry.try_update(|n| *n += 1);
						} else {
							let _ = failed.try_set(true);
						}
						let _ = saving.try_set(false);
					});
				}),
		)
}

fn inclusion(session: &Session, id: &str) -> Element {
	let entity = id.to_owned();
	let (state, retry) = read(("inclusion", id), session, async move |client, token| {
		client.worth_preference(&token, &entity, None).await
	});
	let included = match state {
		Read::Loading => return Text(En.worth_loading()),
		Read::Failed => {
			return calm::error_retry(En.worth_read_error(), move || retry.update(|n| *n += 1));
		}
		Read::Ready(row) => row.include_in_net_worth,
	};
	let key = (session.generation(), id, included);
	let saving = remember_keyed(&key, || false);
	let failed = remember_keyed(&key, || false);
	let session = session.clone();
	let id = id.to_owned();
	View()
		.class("gap-1")
		.child(Text(if included {
			En.worth_included()
		} else {
			En.worth_excluded()
		}))
		.children(
			failed
				.get()
				.then(|| Text(En.worth_unsupported()).role(Role::Alert)),
		)
		.child(
			calm::action(if included {
				En.worth_exclude()
			} else {
				En.worth_include()
			})
			.unavailable(saving.get().then_some(En.worth_saving()))
			.on_press(move || {
				if saving.get_untracked() {
					return;
				}
				saving.set(true);
				let (session, id) = (session.clone(), id.clone());
				tasks::spawn(async move {
					// The reply says what was kept, so the label changes only after it.
					let result = session
						.request(|client, token| {
							let id = id.clone();
							async move { client.worth_preference(&token, &id, Some(!included)).await }
						})
						.await;
					if result.is_ok() {
						let _ = retry.try_update(|n| *n += 1);
					} else {
						let _ = failed.try_set(true);
					}
					let _ = saving.try_set(false);
				});
			}),
		)
}

pub(super) fn badge(session: &Session, budget: &openbudget_api::Entity) -> Option<Element> {
	let ids = [budget.id.clone()?];
	let code = budget.base_currency_code.clone();
	let (state, _) = read_at(
		("badge", ids.clone(), code.clone()),
		session,
		crate::services::live::stamp(&ids[0], crate::services::live::Area::Accounts),
		async move |client, token| {
			client
				.report_net_worth(&token, Some(&ids), Some(&code), None)
				.await
		},
	);
	let Read::Ready(view) = state else {
		return None;
	};
	Some(
		View()
			.class("gap-1")
			.children((!view.is_complete).then(|| {
				crate::components::ledger_icons::Icon::Alert
					.draw("size-4 shrink-0", crate::theme::NEEDS_MONEY_PEN)
					.aria_hidden(false)
					.aria_label(En.prefs_incomplete())
					.test_id("incomplete-net-worth")
			}))
			.child(Text(format!(
				"{} · {}",
				En.worth_title(),
				crate::components::balances::budget_amount(view.net_worth_minor, &view.currency_code)
			)))
			.children(
				warnings(&view)
					.into_iter()
					.map(|warning| Text(warning).class("text-sm")),
			),
	)
}
