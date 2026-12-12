//! The account overview and its transaction register.

mod account;
mod categorise;
mod changes;
mod entry;
mod import;
mod reconcile;
mod selection;
mod table;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod touch;
mod transfer;
mod wallet;

pub(crate) use changes::RegisterMemory;
pub(crate) use entry::HandOver;
pub(crate) use entry::hand_over_input;
use leptoskit::native::Role;
use leptoskit::native::shortcut::Shortcut;
use leptoskit::native::shortcut::use_shortcut;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::AccountBalancesView;
use reactive_graph::traits::UpdateUntracked;

use crate::components::balances::budget_amount;
use crate::components::balances::named_amount;
use crate::components::calm;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::routes::Accounts;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::budget_accounts::AccountsState;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::register;
use crate::services::session;
use crate::services::tasks;
use crate::theme::*;

#[derive(Clone)]
struct Context {
	route: Accounts,
	navigation: Navigation,
	session: session::Session,
	accounts: BudgetAccounts,
	memory: reactive_graph::signal::ArcRwSignal<changes::RegisterState>,
}

impl Context {
	fn open_sheet(&self, route: Accounts, focus: leptoskit::native::FocusRequest) {
		self.memory
			.update(|state| state.sheet_opener = route.sheet.clone().map(|sheet| (sheet, focus)));
		self.navigation.navigate(route);
	}

	fn close_sheet(&self) {
		let opener = self.memory.with_untracked(|state| {
			state
				.sheet_opener
				.as_ref()
				.filter(|(sheet, _)| Some(sheet) == self.route.sheet.as_ref())
				.map(|(_, focus)| *focus)
		});
		match opener {
			Some(opener) => opener.request(),
			// The tab bar's Add opened it.
			None if self.route.sheet.as_deref() == Some("add") => {
				crate::components::budget_shell::focus_add_tab();
			}
			None => {}
		}
		// A CSV handed over for an account that was never made, or an import
		// that was never started, leaves nothing behind.
		if matches!(self.route.sheet.as_deref(), Some("import" | "new-account")) {
			self.memory.update_untracked(|state| {
				state.dropped_csv = None;
				state.review_dropped = false;
			});
		}
		let mut parent = self.route.clone();
		parent.sheet = None;
		if self.route.sheet.as_deref() == Some("transaction")
			|| self.route.sheet.as_deref() == Some("edit") && !docked_register()
		{
			parent.txn = None;
		}
		crate::navigation::return_to(&self.navigation, parent);
	}
}

#[cfg(test)]
use crate::navigation::TEST_WIDTH;

fn docked_register() -> bool {
	crate::navigation::inspector_docks()
}

/// Whether the register draws its table and inline add row, by the shared
/// width model. The shell's viewport signal follows a resize, so the register
/// changes form with the window rather than keeping the width it opened at.
fn wide_register() -> bool {
	crate::navigation::table_width()
}

pub(crate) fn page(route: &Accounts, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};
	if session.signed_out() {
		let navigation = navigation.clone();
		return calm::empty(
			"Sign in to see your accounts.",
			Some(SketchPrimary("Sign in").on_press(move || navigation.replace(Login))),
		);
	}

	let wide = wide_register();
	let accounts = BudgetAccounts::for_budget(&session, &route.entity_id);
	accounts.ensure(&session, navigation, &route.entity_id);
	let memory = session.register_memory.for_budget(&route.entity_id);
	let ctx = Context {
		route: route.clone(),
		navigation: navigation.clone(),
		session,
		accounts,
		memory,
	};

	if route.sheet.is_some() {
		#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
		{
			let back = ctx.clone();
			crate::navigation::on_system_back(move || {
				back.close_sheet();
				true
			});
		}
	}
	let mut body = match accounts.state() {
		AccountsState::Initial | AccountsState::Loading => pencil("Loading accounts", 5),
		AccountsState::Failed => {
			let ctx = ctx.clone();
			calm::error_retry(
				"Could not load accounts. Your entries are safe.",
				move || {
					ctx.accounts
						.load(&ctx.session, &ctx.navigation, &ctx.route.entity_id);
				},
			)
		}
		AccountsState::Ready(items) => {
			let account = route
				.initial_account_id
				.as_ref()
				.and_then(|id| items.iter().find(|item| item.id.as_ref() == Some(id)));
			let account = account.or_else(|| {
				// A desktop opens on every account at once; a register waits for
				// one to be chosen, unless a sheet needs an account to act on.
				if route.initial_account_id.is_some()
					|| !matches!(route.sheet.as_deref(), Some("add" | "transfer" | "import"))
				{
					return None;
				}
				let last = ctx.memory.with(|state| state.last_account.clone());
				let candidates = || {
					items.iter().filter(|item| {
						item.on_budget && register::is_writable(item, &route.entity_id)
					})
				};
				last.and_then(|id| candidates().find(|item| item.id.as_ref() == Some(&id)))
					.or_else(|| candidates().next())
			});
			let register = match account {
				Some(account) => {
					if wide && route.initial_account_id.is_none() && route.sheet.is_none() {
						navigation.replace(Accounts {
							initial_account_id: account.id.clone(),
							..route.clone()
						});
					}
					if register::is_watched_wallet(account) {
						wallet::page(&ctx, account)
					} else {
						register_frame(&ctx, account, wide)
					}
				}
				None => overview(&ctx, &items),
			};
			match route.sheet.as_deref() {
				Some("new-account") => register.child(account::sheet(&ctx, None)),
				Some("add") if account.is_none() => register.child(account::sheet(&ctx, None)),
				Some("transfer") if account.is_none() => {
					register.child(no_account(
						&ctx,
						"Transfer",
						"You need two open transaction accounts to transfer money.",
					))
				}
				Some("import") if account.is_none() => {
					register.child(no_account(
						&ctx,
						"Import transactions",
						"There are no open transaction accounts for this budget.",
					))
				}
				Some(settings) if settings.starts_with("account:") => {
					let id = &settings["account:".len()..];
					register.children(
						items
							.iter()
							.find(|account| account.id.as_deref() == Some(id))
							.map(|account| account::sheet(&ctx, Some(account))),
					)
				}
				_ => register,
			}
		}
	};
	if route.sheet.as_deref() == Some("accounts") {
		let close = ctx.clone();
		if let AccountsState::Ready(items) = accounts.state() {
			body = body.child(ledger_layout::sheet(
				"Accounts",
				"register-sheet",
				ledger_layout::Form::Fit,
				ledger_layout::pane(overview(&ctx, &items)),
				move || close.close_sheet(),
			));
		}
	}
	View()
		.class(BODY)
		.class(paper_ground())
		.class("min-h-0 h-full w-full")
		.child(body)
}

fn no_account(ctx: &Context, title: &str, message: &str) -> Element {
	let close = ctx.clone();
	let done = ctx.clone();
	ledger_layout::sheet(
		title,
		"register-unavailable-sheet",
		ledger_layout::Form::Fit,
		ledger_layout::pane(
			View()
				.class("gap-3")
				.child(calm::sheet_title(title))
				.child(Text(message.to_owned()))
				.child(calm::action("Back to accounts").on_press(move || done.close_sheet())),
		),
		move || close.close_sheet(),
	)
}

fn overview(ctx: &Context, accounts: &[Account]) -> Element {
	let title = if ctx.route.sheet.as_deref() == Some("accounts") {
		let close = ctx.clone();
		View()
			.class("flex-row items-center justify-between")
			.child(calm::sheet_title("Accounts"))
			.child(
				ledger_layout::icon_button("Close accounts", Icon::Close)
					.on_press(move || close.close_sheet()),
			)
	} else {
		calm::title_in("Accounts", crate::theme::MINT)
	};
	// On a desktop page the accounts are cards in a grid; in the phone list
	// and the accounts sheet they are rows.
	let grid = wide_register() && ctx.route.sheet.as_deref() != Some("accounts");
	// The phone's own Accounts page, rather than the list in a sheet.
	let page = !wide_register() && ctx.route.sheet.is_none();
	let mut cards = Vec::new();
	let mut list = View().role(Role::List);
	for (index, account) in accounts
		.iter()
		.filter(|account| account.on_budget || account.closed_at.is_some())
		.enumerate()
	{
		let Some(id) = &account.id else { continue };
		let destination = Accounts::for_account(&ctx.route.entity_id, Some(id.clone()));
		let nav = ctx.navigation.clone();
		let settings_nav = nav.clone();
		let settings = ctx.route.clone().with_sheet(&format!("account:{id}"));
		let overdrawn = calm::overdrawn(account.balance_minor, &account.currency_code)
			.filter(|_| account.kind != "creditCard");
		let status = if account.closed_at.is_some() {
			" · Closed"
		} else if overdrawn.is_some() {
			" · Overdrawn"
		} else {
			""
		};
		if grid {
			cards.push(account_card(
				ctx,
				account,
				index,
				destination,
				settings,
				&format!("{}{status}", calm::account_kind_name(&account.kind)),
				overdrawn,
			));
			continue;
		}
		list = list.child(
			View()
				.class("flex-row items-center gap-1")
				.child(account_kind_tile(
					&account.kind,
					crate::theme::hue_for(&account.name),
					"size-9",
					"size-5",
				))
				.child(
					{
						// On a phone row the debt is said in the line under
						// the name, so the amount keeps to one line.
						let figure = crate::components::balances::account_figure(
							&account.kind,
							account.balance_minor,
							&account.currency_code,
						);
						let (amount, owes) = match figure.strip_suffix(" owed") {
							Some(amount) => (amount.to_owned(), " · Owed"),
							None => (figure.clone(), ""),
						};
						// The type says more than a currency every row shares;
						// a currency shows only where it differs from the
						// budget's.
						let base = ctx
							.session
							.budget_entity(&ctx.route.entity_id)
							.map(|entity| entity.base_currency_code);
						let currency = if base.as_deref() == Some(account.currency_code.as_str()) {
							String::new()
						} else {
							format!(" · {}", account.currency_code)
						};
						crate::components::calm_forms::account_row(
							&account.name,
							&amount,
							overdrawn,
							Some(format!(
								"{}{currency}{status}{owes}",
								calm::account_kind_name(&account.kind)
							)),
							false,
						)
					}
					.class("relative min-h-16 min-w-0 flex-1 px-2")
					.on_press(move || {
						if matches!(nav.current(), crate::routes::Route::Accounts(active) if active.sheet.is_some())
						{
							nav.replace(destination.clone());
						} else {
							nav.navigate(destination.clone());
						}
					}),
				)
				.child(
					ledger_layout::icon_button(
						&format!("Settings for {}", account.name),
						Icon::More,
					)
					.on_press(move || settings_nav.navigate(settings.clone())),
				),
		);
	}
	// What the budget holds across its open accounts, when they share one
	// currency, on a sticker above the list.
	let open: Vec<&Account> = accounts
		.iter()
		.filter(|account| account.on_budget && account.closed_at.is_none())
		.collect();
	let total = open.first().map(|first| first.currency_code.clone()).filter(|code| {
		open.iter().all(|account| &account.currency_code == code)
	}).map(|code| {
		let sum: i64 = open.iter().map(|account| account.balance_minor).sum();
		let figure = budget_amount(sum, &code);
		let note = format!(
			"Across {} open account{}",
			open.len(),
			if open.len() == 1 { "" } else { "s" }
		);
		// On a desktop page the sticker runs the page's width: the total,
		// what is held and owed, and where the money sits.
		let held: i64 = open.iter().map(|account| account.balance_minor.max(0)).sum();
		let owed: i64 = open.iter().map(|account| account.balance_minor.min(0)).sum();
		// The phone page draws the bar too, so the money has a picture on
		// every width; only the accounts sheet stays a plain list.
		let spread = (grid || page).then(|| {
			// What is held is one bar, its shares adding up to the held
			// total; what is owed is listed under it, each card in its own
			// colour, so no percentage mixes the two.
			let shares: Vec<_> = open
				.iter()
				.filter(|account| account.balance_minor > 0)
				.map(|account| {
					crate::components::charts::Share::new(
						account.name.clone(),
						account.balance_minor,
						crate::theme::hue_for(&account.name),
					)
				})
				.collect();
			let debts = open.iter().filter(|account| account.balance_minor < 0).map(|account| {
				let hue = crate::theme::hue_for(&account.name);
				View()
					.class("min-h-9 flex-row items-center gap-2")
					.aria_label(format!(
						"{} owes {}",
						account.name,
						budget_amount(account.balance_minor.saturating_abs(), &code)
					))
					.child(
						View()
							.aria_hidden(true)
							.class("size-3 shrink-0 rounded-[3px] border-2")
							.class(tone_class("border", hue.pen)),
					)
					.child(
						Text(format!("{} · owed", account.name))
							.aria_hidden(true)
							.class("min-w-0 flex-1 truncate text-sm"),
					)
					.child(
						View()
							.aria_hidden(true)
							.class("shrink-0 rounded-md border px-1.5 py-0.5")
							.class(tone_class("border", OVERSPENT_PEN))
							.class(tone_class("bg", crate::theme::CORAL.wash))
							.child(
								Text(budget_amount(account.balance_minor.saturating_abs(), &code))
									.class(crate::theme::FIGURES)
									.class("text-sm font-semibold")
									.class(tone_class("text", OVERSPENT_PEN)),
							),
					)
					.child(
						Text("—")
							.aria_hidden(true)
							.class("w-10 shrink-0 text-end text-[0.8125rem]")
							.class(tone_class("text", INK_3)),
					)
			});
			let phone_key = (!grid && shares.len() > 1).then(|| {
				let total_held: i64 = shares.iter().map(|share| share.minor.max(0)).sum();
				View()
					.aria_hidden(true)
					.class("flex-row flex-wrap items-center gap-x-3 gap-y-1 pt-0.5")
					.children(shares.iter().map(|share| {
						let pct = if total_held > 0 {
							((share.minor.max(0) as f64 / total_held as f64) * 100.0).round() as i64
						} else {
							0
						};
						View()
							.class("flex-row items-center gap-1.5")
							.child(
								View()
									.class("size-2.5 shrink-0 rounded-[2px] border")
									.class(tone_class("border", share.hue.pen))
									.class(tone_class("bg", share.hue.fill)),
							)
							.child(
								Text(format!("{} {pct}%", share.label))
									.class("text-[0.8125rem] font-medium")
									.class(tone_class("text", INK_2)),
							)
					}))
			});
			// Beside the total on a desk; under it on a phone, where a
			// growing face would stretch the sticker without bound.
			View()
				.class(if grid { "min-w-0 flex-1 gap-2 pt-1" } else { "min-w-0 gap-2 pt-3" })
				.child(
					Text(if owed < 0 {
						format!(
							"Held {} · Owed {}",
							budget_amount(held, &code),
							budget_amount(-owed, &code)
						)
					} else {
						format!("Held {}", budget_amount(held, &code))
					})
					.class("text-sm font-semibold"),
				)
				.child({
					let bar = crate::components::charts::ShareBar::new(
						"accounts-spread",
						"Held, by account",
						code.clone(),
						shares,
					);
					if grid { bar.wide().render() } else { bar.render_bar() }
				})
				.children(phone_key)
				.children((grid && owed < 0).then(|| {
					View()
						.class("gap-0 pt-1")
						.child(calm::rule(calm::Rule::Light))
						.children(debts)
				}))
		});
		crate::components::sketch::sticker(
			crate::theme::MINT,
			73,
			View()
				.class(if grid { "flex-row items-start gap-8 px-5 py-3" } else { "px-4 py-3" })
				.child(View()
				.class("gap-1")
				.test_id("accounts-total")
				.aria_label(format!("In your budget {}. {note}", calm::spoken_amount(&figure)))
				.child(
					Text("IN YOUR BUDGET")
						.aria_hidden(true)
						.class("text-[0.8125rem] font-bold tracking-wider"),
				)
				.child(
					Text(figure)
						.aria_hidden(true)
						.class(crate::theme::FIGURES)
						.class("text-2xl")
						.class(crate::theme::LARGE_LEADING),
				)
				.child(
					Text(note)
						.aria_hidden(true)
						.class("text-sm")
						.class(tone_class("text", crate::theme::INK_2)),
				))
				.children(spread),
		)
	});
	if grid && !cards.is_empty() {
		list = View()
			.role(Role::List)
			.class("flex-row flex-wrap gap-3.5")
			.children(cards);
	}
	if list.children.is_empty() {
		list = calm::empty("No accounts yet.", None);
	}
	let tracking = tracking_section(ctx, accounts, grid);
	let wallets = wallets_section(ctx, accounts);
	let trend = (grid || page).then(|| net_worth_trend(ctx)).flatten();
	let notice = ctx.memory.with(|state| state.notice().to_owned());
	let dismiss = ctx.memory.clone();
	let notice = (!notice.is_empty()).then(|| {
		ledger_layout::notice(notice, None, None, move || {
			dismiss.update(|state| state.announce(String::new()));
		})
	});
	ScrollView().class("min-h-0 flex-1").child(
		View()
			.test_id("accounts-overview")
			.class("w-full gap-3.5 px-4 py-3 min-[600px]:px-6")
			.child(
				View()
					.class("flex-row flex-wrap items-center justify-between gap-2")
					.child(title)
					.children(
						matches!(ctx.route.sheet.as_deref(), None | Some("accounts")).then(|| {
							let nav = ctx.navigation.clone();
							let target = ctx.route.clone().with_sheet("new-account");
							SketchPrimary("Add account")
								.class("max-w-[9.5rem]")
								.on_press(move || nav.navigate(target.clone()))
						}),
					),
			)
			.children(notice)
			.children(total)
			.child(list)
			.children(tracking)
			.children(trend)
			.child(wallets),
	)
}

#[cfg(test)]
thread_local! {
	/// Whether tests that mount the desktop overview answer the net worth
	/// read. Off by default, so the many overview tests need not reply to it.
	pub(crate) static READS_NET_WORTH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn reads_net_worth() -> bool {
	#[cfg(test)]
	return READS_NET_WORTH.get();
	#[cfg(not(test))]
	true
}

/// Up to twelve months of net worth under the accounts. Read once per
/// sign-in and budget.
fn net_worth_trend(ctx: &Context) -> Option<Element> {
	use chrono::Datelike;
	if !reads_net_worth() {
		return None;
	}
	let entity = ctx.route.entity_id.clone();
	let session = ctx.session.clone();
	let zone = session
		.budget_entity(&entity)
		.map(|entity| entity.time_zone)
		.unwrap_or_else(|| "UTC".to_owned());
	let today = crate::services::entity_today(&zone)?;
	let first = today.with_day(1)?;
	let from = (0..11).try_fold(first, |month, _| {
		(month - chrono::Duration::days(1)).with_day(1)
	})?;
	let history = remember_keyed(
		&("net-worth", session.generation(), &entity),
		|| None::<openbudget_serverpod_client::NetWorthHistory>,
	);
	let read_key = ("net-worth-read", session.generation(), entity.clone());
	remember_keyed(&read_key, move || {
		tasks::spawn(async move {
			let (from, to) = (from.to_string(), today.to_string());
			let read = session
				.request(move |client, token| {
					let (entity, from, to) = (entity.clone(), from.clone(), to.clone());
					async move { client.report_net_worth_history(&token, &entity, &from, &to).await }
				})
				.await;
			if let Ok(read) = read {
				let _ = history.try_set(Some(read));
			}
		});
		true
	});
	let history = history.get()?;
	// Months before the first account held anything are left out, rather
	// than drawn as a flat line at nothing the budget never had.
	let first = history
		.points
		.iter()
		.position(|point| point.assets_minor != 0 || point.liabilities_minor != 0)?;
	let points = &history.points[first..];
	if points.len() < 2 {
		return None;
	}
	let currency = history.currency_code.clone();
	let labels: Vec<String> = points
		.iter()
		.map(|point| {
			chrono::NaiveDate::parse_from_str(point.date.get(..10).unwrap_or(""), "%Y-%m-%d")
				.map(|date| date.format("%b").to_string())
				.unwrap_or_default()
		})
		.collect();
	let values: Vec<i64> = points.iter().map(|point| point.net_worth_minor).collect();
	let (start, end) = (values[0], values[values.len() - 1]);
	let change = end.saturating_sub(start);
	let opening = budget_amount(start, &currency);
	let closing = budget_amount(end, &currency);
	let movement = match change.signum() {
		0 => "unchanged".to_owned(),
		1 => format!("up {}", budget_amount(change, &currency)),
		_ => format!("down {}", budget_amount(change.saturating_abs(), &currency)),
	};
	let words = format!(
		"Net worth was {opening} at the end of {} and is {closing} today, {movement} since then.",
		labels[0],
	);
	let incomplete = points.iter().any(|point| !point.is_complete);
	let last = values.len() - 1;
	Some(
		View()
			.class("min-w-0 gap-1.5")
			.test_id("accounts-net-worth")
			.child(calm::section_heading(&if points.len() == 12 {
				"Net worth, last 12 months".to_owned()
			} else {
				format!("Net worth since {}", labels[0])
			}))
			.child(if let [from, to] = points {
				compare_net_worth(
					(&from.date, opening),
					(&to.date, closing),
					change,
					&movement,
					words,
				)
			} else {
				crate::components::charts::LineChart::new("net-worth-trend", words, currency, labels)
					.series(
						crate::components::charts::Series::new("Net worth", values, crate::theme::MINT)
							.stroke(crate::components::charts::Stroke::Area),
					)
					.height(108.0)
					.now(last)
					.render()
			})
			.children(incomplete.then(|| {
				Text("Some balances had no exchange rate for a date and are left out there.")
					.class("text-sm")
					.class(tone_class("text", INK_2))
			})),
	)
}

/// Two observations need labels and a direction, without a full set of axes.
fn compare_net_worth(
	from: (&str, String),
	to: (&str, String),
	change: i64,
	movement: &str,
	words: String,
) -> Element {
	let hue = match change.signum() {
		-1 => CORAL,
		0 => GRAPE,
		_ => MINT,
	};
	let long = [&from.1, &to.1]
		.iter()
		.any(|amount| amount.chars().count() > 10);
	let endpoint = |(date, amount): (&str, String)| {
		View()
			.class("min-w-0 gap-0.5")
			.child(
				Text(crate::components::calm_forms::display_date(date))
					.class("text-[0.8125rem]")
					.class(tone_class("text", INK_3)),
			)
			.child(
				Text(amount)
					.class(FIGURES)
					.class("text-lg")
					.class(LARGE_LEADING),
			)
	};
	// Only the direction matters in this stroke. Normalising also keeps the
	// distance between opposite signed extremes in range for the sparkline.
	let line = crate::components::charts::sparkline(&[0, change.signum()], hue, movement);
	let comparison = View()
		.test_id("net-worth-trend")
		.role(Role::Img)
		.class("w-full max-w-[28rem] gap-2 py-1")
		.class(if long {
			"items-start"
		} else {
			"flex-row items-center"
		})
		.child(endpoint(from))
		.child(
			View()
				.class(if long {
					"flex-row flex-wrap items-center gap-2"
				} else {
					"min-w-0 flex-1 items-center"
				})
				.child(line)
				.child(
					Text(movement.to_owned())
						.class("text-sm font-bold text-center")
						.class(tone_class("text", hue.pen)),
				),
		)
		.child(endpoint(to).class(if long {
			"items-end self-end"
		} else {
			"items-end"
		}));
	View()
		.class("gap-1")
		.child(calm::spoken(comparison, words.clone()))
		.child(
			Text(words)
				.aria_hidden(true)
				.class("text-sm")
				.class(tone_class("text", INK_2)),
		)
}

/// Distinct hand-drawn icon per account kind so accounts with matching initials
/// (e.g. Monzo Current and Marcus Savings) read immediately at a glance.
fn account_kind_icon(kind: &str) -> Icon {
	match kind {
		"checking" => Icon::Accounts,
		"savings" | "cash" => Icon::Wallet,
		"creditCard" | "loan" => Icon::Transfer,
		"investment" => Icon::Reflect,
		_ => Icon::Accounts,
	}
}

fn account_kind_tile(kind: &str, hue: crate::theme::Hue, box_size: &str, icon_size: &str) -> Element {
	View()
		.aria_hidden(true)
		.class("shrink-0 items-center justify-center rounded-lg border-2")
		.class(box_size)
		.class(tone_class("bg", crate::theme::PAPER))
		.class(tone_class("border", hue.pen))
		.child(account_kind_icon(kind).draw(icon_size, hue.pen))
}

/// One account as a card on the desktop overview: its hue's sticker with
/// the name, kind and balance, opening its register; its settings sit in
/// the corner.
fn account_card(
	ctx: &Context,
	account: &Account,
	index: usize,
	destination: Accounts,
	settings: Accounts,
	kind: &str,
	overdrawn: Option<String>,
) -> Element {
	let hue = crate::theme::hue_for(&account.name);
	let on = crate::theme::OPENBUDGET.on(hue.wash);
	// What a card owes reads as a debt in words, not a minus sign.
	let figure = crate::components::balances::account_figure(
		&account.kind,
		account.balance_minor,
		&account.currency_code,
	);
	let nav = ctx.navigation.clone();
	let settings_nav = ctx.navigation.clone();
	let open = Pressable(account.name.clone());
	let open = match overdrawn.clone() {
		Some(description) => open.aria_description(description),
		None => open,
	};
	View()
		.role(Role::ListItem)
		.test_id("accounts-card")
		// Cards share the row, from 16rem each up to 28rem, so a few fill
		// the page and a lone one does not stretch across it.
		.class("relative min-w-[16rem] max-w-[28rem] flex-1 basis-0")
		.child(
			open.class("h-full min-w-0")
				.on_press(move || nav.navigate(destination.clone()))
				.child(crate::components::sketch::tall_sticker(
					hue,
					90 + index as i64 * 7,
					View()
						.class("gap-1.5 px-4 pt-2.5 pb-3")
						.child(
							View()
								.class("flex-row items-center gap-2 pr-10")
								.child(account_kind_tile(&account.kind, hue, "size-8", "size-4"))
								.child(
									View()
										.class("min-w-0 flex-1")
										.child(calm::one_line(
											account.name.clone(),
											calm::Line::Body,
											&format!("font-semibold {}", tone_class("text", on)),
										))
										.child(
											Text(kind.to_owned())
												.class("text-[0.8125rem]")
												.class(tone_class("text", on)),
										),
								),
						)
						.child({
							// "owed" is a caption under a card's figure, not
							// part of the hero number.
							let (amount, caption) = match figure.strip_suffix(" owed") {
								Some(amount) => (amount.to_owned(), Some("owed")),
								None => (figure.clone(), None),
							};
							View()
								.class("flex-row flex-wrap items-end gap-x-2")
								.child(
									Text(amount)
										.class(FIGURES)
										.class("text-3xl")
										.class(crate::theme::LARGE_LEADING)
										.class(tone_class(
											"text",
											if overdrawn.is_some() { OVERSPENT_PEN } else { on },
										)),
								)
								.children(caption.map(|caption| {
									Text(caption)
										.class("pb-1 text-sm font-semibold")
										.class(tone_class("text", on))
								}))
						}),
				)),
		)
		.child(
			View().class("absolute top-1 right-3").child(
				ledger_layout::icon_button(&format!("Settings for {}", account.name), Icon::More)
					.on_press(move || settings_nav.navigate(settings.clone())),
			),
		)
}

/// Open off-budget accounts (investments, loans, assets) tracked for net worth
/// so the total in Net worth reconciles visibly with the accounts on screen.
fn tracking_section(ctx: &Context, accounts: &[Account], grid: bool) -> Option<Element> {
	let tracking: Vec<&Account> = accounts
		.iter()
		.filter(|account| {
			!account.on_budget
				&& account.closed_at.is_none()
				&& !register::is_watched_wallet(account)
		})
		.collect();
	if tracking.is_empty() {
		return None;
	}
	let body = if grid {
		let cards = tracking.iter().enumerate().filter_map(|(index, account)| {
			let id = account.id.as_ref()?;
			let destination = Accounts::for_account(&ctx.route.entity_id, Some(id.clone()));
			let settings = ctx.route.clone().with_sheet(&format!("account:{id}"));
			let overdrawn = calm::overdrawn(account.balance_minor, &account.currency_code);
			Some(account_card(
				ctx,
				account,
				index + 20,
				destination,
				settings,
				calm::account_kind_name(&account.kind),
				overdrawn.filter(|_| account.kind != "creditCard" && account.kind != "loan"),
			))
		});
		View()
			.role(Role::List)
			.aria_label("Outside your budget")
			.class("flex-row flex-wrap gap-3.5")
			.children(cards)
	} else {
		let mut list = View().role(Role::List).aria_label("Outside your budget");
		for account in &tracking {
			let Some(id) = &account.id else { continue };
			let destination = Accounts::for_account(&ctx.route.entity_id, Some(id.clone()));
			let nav = ctx.navigation.clone();
			let settings_nav = nav.clone();
			let settings = ctx.route.clone().with_sheet(&format!("account:{id}"));
			let figure = crate::components::balances::account_figure(
				&account.kind,
				account.balance_minor,
				&account.currency_code,
			);
			let overdrawn = calm::overdrawn(account.balance_minor, &account.currency_code);
			list = list.child(
				View()
					.class("flex-row items-center gap-1")
					.child(account_kind_tile(
						&account.kind,
						crate::theme::hue_for(&account.name),
						"size-9",
						"size-5",
					))
					.child(
						crate::components::calm_forms::account_row(
							&account.name,
							&figure,
							overdrawn.filter(|_| account.kind != "creditCard"),
							Some(calm::account_kind_name(&account.kind).to_owned()),
							false,
						)
						.class("relative min-h-16 min-w-0 flex-1 px-2")
						.on_press(move || {
							if matches!(nav.current(), crate::routes::Route::Accounts(active) if active.sheet.is_some())
							{
								nav.replace(destination.clone());
							} else {
								nav.navigate(destination.clone());
							}
						}),
					)
					.child(
						ledger_layout::icon_button(
							&format!("Settings for {}", account.name),
							Icon::More,
						)
						.on_press(move || settings_nav.navigate(settings.clone())),
					),
			);
		}
		list
	};
	Some(
		View()
			.test_id("accounts-tracking")
			.class("gap-1.5")
			.child(
				View()
					.class("w-full flex-row flex-wrap items-center gap-x-3 gap-y-0.5")
					.child(calm::section_heading("Outside your budget"))
					.child(
						Text("Tracked in net worth, outside envelopes.")
							.class("min-w-0 max-w-full text-sm")
							.class(tone_class("text", INK_2)),
					),
			)
			.child(body),
	)
}

/// The budget's watched wallets, apart from the accounts it spends from:
/// their value is read from a chain and kept outside the budget.
fn wallets_section(ctx: &Context, accounts: &[Account]) -> Element {
	let mut list = View().role(Role::List).aria_label("Watched wallets");
	for account in accounts
		.iter()
		.filter(|account| register::is_watched_wallet(account) && account.closed_at.is_none())
	{
		let Some(id) = &account.id else { continue };
		let destination = Accounts::for_account(&ctx.route.entity_id, Some(id.clone()));
		let nav = ctx.navigation.clone();
		list = list.child(
			crate::components::calm_forms::account_row(
				&account.name,
				&named_amount(account.balance_minor, &account.currency_code),
				None,
				Some("Watched wallet".to_owned()),
				false,
			)
			.class("relative min-h-16 min-w-0 px-2")
			.child(Icon::Right.draw("size-4", INK_3))
			.on_press(move || {
				if matches!(nav.current(), crate::routes::Route::Accounts(active) if active.sheet.is_some())
				{
					nav.replace(destination.clone());
				} else {
					nav.navigate(destination.clone());
				}
			}),
		);
	}
	let opener = leptoskit::native::FocusRequest::new();
	let session = ctx.session.clone();
	let navigation = ctx.navigation.clone();
	let watch = ledger_layout::quiet_action("Watch a wallet", Icon::Wallet)
		.test_id("accounts-watch-wallet")
		.focus_on(opener)
		.on_press(move || {
			crate::components::intake::watch_wallet(&session, &navigation, Some(opener))
		});
	View()
		.test_id("accounts-wallets")
		.class("gap-1")
		.child(
			View()
				.class("gap-0.5")
				.child(calm::section_heading("Wallets"))
				.child(
					Text(if list.children.is_empty() {
						"Track a cash or crypto wallet's value without budgeting it."
					} else {
						"Outside your budget"
					})
					.class("text-sm")
					.class(tone_class("text", INK_2)),
				),
		)
		.children((!list.children.is_empty()).then_some(list))
		.child(watch)
}

#[derive(Clone, Default)]
enum Balances {
	#[default]
	Loading,
	Ready(AccountBalancesView),
	Failed,
}

fn load_balances(ctx: &Context, account_id: &str, balances: RwSignal<Balances>) {
	let session = ctx.session.clone();
	let account_id = account_id.to_owned();
	let generation = session.generation();
	balances.set(Balances::Loading);
	tasks::spawn(async move {
		let result = session
			.request(move |client, token| {
				let account_id = account_id.clone();
				async move { client.account_balances(&token, &account_id).await }
			})
			.await;
		if balances.try_get_untracked().is_some() && session.generation() == generation {
			balances.set(match result {
				Ok(value) => Balances::Ready(value),
				Err(_) => Balances::Failed,
			});
		}
	});
}

fn balance_strip(ctx: &Context, account: &Account, balances: RwSignal<Balances>) -> Element {
	let currency = &account.currency_code;
	let hue = crate::theme::hue_for(&account.name);
	let on = crate::theme::OPENBUDGET.on(hue.wash);
	let figure = |label: &str, value: Option<i64>, emphasize_negative: bool| {
		View()
			.class("min-w-0 gap-0.5 pb-0.5 min-[900px]:items-end")
			.child(
				Text(label.to_owned())
					.class("text-[0.8125rem] font-semibold")
					.class(tone_class("text", INK_2)),
			)
			.children(value.map(|minor| {
				let pen = if emphasize_negative && minor < 0 {
					OVERSPENT_PEN
				} else {
					on
				};
				Text(budget_amount(minor, currency))
					.class(FIGURES)
					.class("text-lg font-semibold")
					.class(tone_class("text", pen))
			}))
			.children(
				value
					.is_none()
					.then(|| ledger_layout::pencil_mark("M1 12 Q44 10 99 12", "h-4 w-12")),
			)
	};
	let state = balances.get();
	let (working, cleared, uncleared) = match &state {
		Balances::Loading => (None, None, None),
		Balances::Ready(value) => {
			(
				Some(value.balance_minor),
				Some(value.cleared_minor),
				Some(value.uncleared_minor),
			)
		}
		Balances::Failed => (Some(account.balance_minor), None, None),
	};
	let working_balance = View()
		.class("min-w-0 gap-1 max-[599px]:flex-row max-[599px]:flex-wrap max-[599px]:items-center")
		.child(
			Text("BALANCE")
				.class("text-[0.8125rem] font-bold tracking-wider")
				.class(tone_class("text", on)),
		)
		.children(working.map(|minor| {
			let formatted = budget_amount(minor, currency);
			View()
				.class("min-w-0 gap-1")
				.child(calm::money_marker(
					MoneyState::of(minor),
					&formatted,
					"text-2xl",
					"size-5",
					75,
				))
				.children(calm::overdrawn(minor, currency).map(|meaning| {
					Text(meaning)
						.class("text-[0.8125rem]")
						.class(tone_class("text", OVERSPENT_PEN))
				}))
		}))
		.children(
			working
				.is_none()
				.then(|| ledger_layout::pencil_mark("M1 12 Q44 10 99 12", "h-5 w-20")),
		);
	let mut strip = View()
		.test_id("register-balances")
		.class("flex-row flex-wrap items-end justify-between gap-x-8 min-[900px]:gap-x-12 gap-y-0.5 px-4 py-1.5 min-[360px]:gap-y-2 min-[360px]:py-3 min-[900px]:px-5 min-[900px]:py-3.5")
		.child(working_balance);
	if !matches!(state, Balances::Failed) {
		strip = strip.child(
			View()
				.class("flex-row flex-wrap items-end gap-x-6 min-[900px]:gap-x-8 gap-y-1")
				.child(figure("Cleared", cleared, false))
				.child(figure("Uncleared", uncleared, true)),
		);
	} else if let Some(id) = account.id.clone() {
		let ctx = ctx.clone();
		strip = strip.child(calm::error_retry(
			"Could not load cleared balances. Your transactions are safe.",
			move || load_balances(&ctx, &id, balances),
		));
	}
	crate::components::sketch::sticker(hue, 74, strip)
}

fn disclosure(label: &str, expanded: bool) -> Element {
	let icon = if expanded { Icon::Down } else { Icon::Right };
	ledger_layout::quiet_action(label, icon)
		.aria_expanded(expanded)
		.class(tone_class("bg", if expanded { SELECT } else { MIST }))
}

fn register_frame(ctx: &Context, account: &Account, wide: bool) -> Element {
	let Some(id) = &account.id else {
		return calm::empty("This account is unavailable.", None);
	};
	let key = (ctx.session.generation(), &ctx.route.entity_id, id);
	let balances = remember_keyed(&key, Balances::default);
	remember_keyed(&key, || {
		load_balances(ctx, id, balances);
		true
	});
	let nav = ctx.navigation.clone();
	let parent = Accounts::new(&ctx.route.entity_id);
	let picker = ctx.route.clone().with_sheet("accounts");
	let picker_nav = ctx.navigation.clone();
	let settings_nav = ctx.navigation.clone();
	let settings_route = ctx.route.clone().with_sheet("account");
	let add = ctx.clone();
	let add_route = ctx.route.clone().with_sheet("add");
	let transfer = ctx.clone();
	let transfer_route = Accounts {
		txn: None,
		..ctx.route.clone()
	}
	.with_sheet("transfer");
	let reconcile = ctx.clone();
	let reconcile_route = ctx.route.clone().with_sheet("reconcile");
	let import = ctx.clone();
	let import_route = ctx.route.clone().with_sheet("import");
	let writable = register::is_writable(account, &ctx.route.entity_id);
	let add_focus = leptoskit::native::FocusRequest::new();
	let reconcile_focus = leptoskit::native::FocusRequest::new();
	let transfer_focus = leptoskit::native::FocusRequest::new();
	let import_focus = leptoskit::native::FocusRequest::new();
	let ledger = table::Ledger::new(ctx, account, id, balances, wide);
	let selected = ledger.selected_row();
	let keyboard = ledger.clone();
	let adding = writable && ctx.route.sheet.as_deref() == Some("add");
	let help = ctx.clone();
	use_shortcut(Shortcut::key("?").shift().unless_typing(), move || {
		if help.route.sheet.is_none() {
			help.navigation
				.navigate(help.route.clone().with_sheet("shortcuts"));
		}
	});
	let importer = ctx.clone();
	use_shortcut(Shortcut::key("i").unless_typing(), move || {
		if writable && importer.route.sheet.is_none() {
			importer
				.navigation
				.navigate(importer.route.clone().with_sheet("import"));
		}
	});
	// The Edit menu's Undo is the notice's.
	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	if writable {
		let undo = ledger.clone();
		crate::navigation::on_undo(
			ledger
				.can_undo()
				.then(|| std::rc::Rc::new(move || undo.undo()) as std::rc::Rc<dyn Fn()>),
			None,
		);
	}
	let categoriser = ledger.clone();
	use_shortcut(Shortcut::key("r").unless_typing(), move || {
		if writable && categoriser.ctx.route.sheet.is_none() {
			categoriser.choose_categories();
		}
	});

	let phone = crate::navigation::phone_width();
	let actions = remember_keyed(&key, || false);
	let controls = View()
		.class("shrink-0")
		.child(
			View()
				.class("shrink-0 gap-0.5 px-4 min-[360px]:gap-1 min-[360px]:pt-1 min-[600px]:gap-2 min-[600px]:pt-3 min-[600px]:px-6")
				.child(
					View()
						.class("flex-row flex-wrap items-center justify-between min-[900px]:hidden")
						.child(
							Pressable("Back to accounts")
								.class("min-h-11 flex-row items-center gap-1")
								.child(Icon::Left.draw("size-4", BALLPOINT))
								.child(Text("Accounts").class(BODY))
								.on_press(move || crate::navigation::return_to(&nav, parent.clone())),
						)
						.children((phone && writable).then(|| {
							disclosure("Actions", actions.get())
								.aria_description("Reconcile, transfer or import transactions.")
								.on_press(move || actions.update(|open| *open = !*open))
						})),
				)
				.child(
					View()
						.class("flex-row flex-wrap items-center justify-between gap-x-3 gap-y-1")
						.child(
							View()
								.class("min-w-0 flex-row items-center gap-2")
								.child(calm::title_in(&account.name, crate::theme::MINT))
								.child(
									View()
										.class("shrink-0 rounded-md px-2 py-1")
										.class(tone_class("bg", MIST_2))
										.child(
											Text(account.currency_code.clone())
												.class("text-[0.8125rem] font-bold"),
										),
								)
								.child(
									ledger_layout::icon_button("Choose account", Icon::Down)
										.class("hidden min-[900px]:flex")
										.on_press(move || picker_nav.navigate(picker.clone())),
								)
								.child(
									ledger_layout::icon_button("Account settings", Icon::More)
										.on_press(move || {
											settings_nav.navigate(settings_route.clone())
										}),
								),
						)
						.children((wide && writable && !adding).then(|| {
							let add = add.clone();
							let add_route = add_route.clone();
							SketchPrimary("Add transaction")
								.class("max-w-[12rem]")
								.focus_on(add_focus)
								.on_press(move || add.open_sheet(add_route.clone(), add_focus))
						})),
				)
				.child(balance_strip(ctx, account, balances))
				.children((!wide && writable && !adding).then(|| {
					SketchPrimary("Add transaction")
						.focus_on(add_focus)
						.on_press(move || add.open_sheet(add_route.clone(), add_focus))
				}))
				.children((writable && (!phone || actions.get())).then(|| {
					View()
						.class("flex-row flex-wrap gap-x-2")
						.child(
							ledger_layout::quiet_action("Reconcile", Icon::Check)
								.focus_on(reconcile_focus)
								.on_press(move || {
									reconcile.open_sheet(reconcile_route.clone(), reconcile_focus)
								}),
						)
						.child(
							ledger_layout::quiet_action("Transfer", Icon::Transfer)
								.focus_on(transfer_focus)
								.on_press(move || {
									transfer.open_sheet(transfer_route.clone(), transfer_focus)
								}),
						)
						.child(
							ledger_layout::quiet_action("Import", Icon::Import)
								.focus_on(import_focus)
								.on_press(move || {
									import.open_sheet(import_route.clone(), import_focus)
								}),
						)
				})),
		)
		.child(ledger.toolbar(phone))
		.child(ledger.notice())
		.children(ledger.bulk_bar());
	let register = View()
		.test_id("account-register")
		.on_key(move |key| keyboard.keyboard(key))
		.class("min-h-0 min-w-0 flex-1")
		.child(ledger.table(
			controls,
			(adding && wide).then(|| entry::form(&ledger, true)),
			phone,
		))
		.children((adding && !wide).then(|| entry::form(&ledger, false)));
	let sheet = ctx.route.sheet.as_deref();
	let details = selected.as_ref().map(|row| ledger.details(row));
	let close = ctx.clone();
	let modal = match sheet {
		Some("account") => Some(account::sheet(ctx, Some(account))),
		Some("import") if writable => Some(import::sheet(&ledger)),
		Some("reconcile") if writable => Some(reconcile::sheet(&ledger)),
		Some("categorise") if writable => Some(categorise::sheet(&ledger)),
		Some("shortcuts") => Some(register_shortcuts(ctx)),
		Some("transfer") if writable => {
			Some(transfer::sheet(
				&ledger,
				selected.as_ref().filter(|row| row.transfer_peer.is_some()),
			))
		}
		Some("edit") if !wide => {
			selected
				.as_ref()
				.map(|row| selection::editor(&ledger, row, false))
		}
		Some("transaction") | None if !ledger.docked => {
			details.clone().map(|(header, detail)| {
				ledger_layout::sheet(
					"Transaction details",
					"register-detail-sheet",
					ledger_layout::Form::Fit,
					ledger_layout::Parts::new(ledger_layout::pane(detail)).header(header),
					move || {
						if close.route.sheet.is_some() {
							close.close_sheet();
						} else {
							close.navigation.replace(Accounts {
								txn: None,
								..close.route.clone()
							});
						}
					},
				)
			})
		}
		_ => None,
	};
	View()
		.class("min-h-0 min-w-0 flex-1 flex-row")
		.child(register)
		.children((ledger.docked && !adding).then_some(details).flatten().map(
			|(header, detail)| {
				View()
					.role(Role::Complementary)
					.test_id("register-inspector")
					.class("relative w-[360px] shrink-0 min-[1600px]:w-[400px]")
					.child(calm::column_rule(calm::Rule::Light))
					.child(ledger_layout::docked_header(header))
					.child(ledger_layout::pane(detail).class("min-w-0 grow"))
			},
		))
		.children(modal)
}

fn pencil(label: &str, rows: usize) -> Element {
	View()
		.test_id("register-pencil")
		.aria_label(label.to_owned())
		.class("gap-3 px-4 py-4")
		.child(
			Text("Sketching the page while your numbers arrive…")
				.test_id("register-pencil-slow")
				.class("text-sm"),
		)
		.children((0..rows).map(|_| {
			View()
				.class("h-9 gap-2")
				.child(
					View()
						.class("flex-row justify-between")
						.child(ledger_layout::pencil_mark(
							"M1 12 Q44 10 99 12",
							"h-3 w-1/3",
						))
						.child(ledger_layout::pencil_mark(
							"M1 12 Q44 10 99 12",
							"h-3 w-1/6",
						)),
				)
				.child(ledger_layout::pencil_mark(
					"M1 12 Q44 10 99 12",
					"h-3 w-full",
				))
		}))
}

/// The keys the register answers, as its shortcut sheet and Settings list
/// them.
pub(crate) const REGISTER_SHORTCUTS: [(&str, &str); 19] = [
	("Add transaction", "N"),
	("Start an amount from the Date cell", "0–9"),
	("Search transactions", "/"),
	("Jot: add, go or ask", "Command+K, Ctrl+K or /"),
	("Import CSV", "I"),
	("Move between rows", "Up or Down arrow"),
	("Check a transaction", "Space / X"),
	("Extend selection", "Shift+Up or Shift+Down"),
	("Select all visible rows", "Command+A or Ctrl+A"),
	("Edit selected transaction", "Enter"),
	("Show split categories", "S"),
	("Change selected categories", "R"),
	("Change cleared status", "C"),
	("Delete selected transaction", "Delete"),
	("Undo a change", "Command+Z or Ctrl+Z"),
	("Switch money in or out", "+ / −"),
	("Save and add another", "Enter"),
	("Save and close", "Shift + Enter"),
	("Close a sheet or keep a draft", "Esc"),
];

fn register_shortcuts(ctx: &Context) -> Element {
	let close = ctx.clone();
	let dismiss = ctx.clone();
	let content = View()
		.class("gap-2")
		.child(
			View()
				.class("flex-row items-center justify-between")
				.child(calm::sheet_title("Keyboard shortcuts"))
				.child(
					ledger_layout::icon_button("Close keyboard shortcuts", Icon::Close)
						.on_press(move || close.close_sheet()),
				),
		)
		.children(REGISTER_SHORTCUTS.map(|(action, keys)| {
			View()
				.class("relative min-h-9 flex-row items-center gap-3")
				.child(calm::row_rule(calm::Rule::Light))
				.child(Text(action).class("min-w-0 flex-1 text-sm"))
				.child(Text(keys).class("text-end text-sm font-semibold"))
		}));
	ledger_layout::sheet(
		"Keyboard shortcuts",
		"register-shortcuts",
		ledger_layout::Form::Full,
		ledger_layout::Parts::titled(content),
		move || dismiss.close_sheet(),
	)
}

#[cfg(test)]
mod tests;
