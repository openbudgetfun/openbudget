//! Reconciling an account its bank updates, in one press: ask the bank for
//! anything new, compare, and lock what agrees.
//!
//! When the two differ, nothing changes. The difference is shown with what
//! is likely behind it, and an entry to make it up is only ever added after
//! the person has said yes to that amount.

use openbudget_api::BankCheck;
use openbudget_api::BankGap;
use openbudget_api::BankGapKind as Kind;

use super::*;
use crate::components::account_register::table::Ledger;
use crate::components::sketch::SketchPrimary;
use crate::routes::Route;

#[derive(Clone, Default, PartialEq)]
enum Phase {
	#[default]
	Updating,
	Comparing,
	/// The bank could not be asked, or has ended access.
	NoUpdate,
	Failed,
	Answer(BankCheck),
	/// The person would rather go by a statement.
	Statement,
}

#[derive(Clone)]
struct Check {
	ledger: Ledger,
	banks: Banks,
	feed: BankFeed,
	phase: RwSignal<Phase>,
	/// Whether to ask before adding an adjustment.
	asking: RwSignal<bool>,
}

impl Check {
	fn update(&self) {
		let flow = self.clone();
		let ctx = self.ledger.ctx.clone();
		let generation = ctx.session.generation();
		self.asking.set(false);
		if self.feed.link == Some(Health::Ended) {
			self.phase.set(Phase::NoUpdate);
			return;
		}
		self.phase.set(Phase::Updating);
		tasks::spawn(async move {
			let id = flow.feed.id.clone();
			let result = ctx
				.session
				.request_once(generation, |client, token| async move {
					client.bank_feed_update(&token, &id).await
				})
				.await;
			if ctx.session.generation() != generation {
				return;
			}
			let next = match result {
				Ok(feed) => {
					flow.banks.put(feed);
					flow.refresh();
					flow.compare(None);
					return;
				}
				Err(_) => Phase::NoUpdate,
			};
			flow.banks.load(&ctx);
			let _ = flow.phase.try_set(next);
		});
	}

	/// Reads the account again, and every balance beside it.
	fn refresh(&self) {
		let ctx = &self.ledger.ctx;
		self.ledger.load(false);
		self.ledger.refresh_balances();
		ctx.accounts.refresh(&ctx.session, &ctx.route.entity_id);
	}

	/// Compares, and with `adjust` adds an entry of that amount.
	fn compare(&self, adjust: Option<i64>) {
		if self.phase.try_set(Phase::Comparing).is_some() {
			return;
		}
		let flow = self.clone();
		let ctx = self.ledger.ctx.clone();
		let generation = ctx.session.generation();
		tasks::spawn(async move {
			let id = flow.feed.id.clone();
			let result = ctx
				.session
				.request_once(generation, |client, token| async move {
					client.bank_feed_reconcile(&token, &id, adjust).await
				})
				.await;
			if ctx.session.generation() != generation {
				return;
			}
			let next = match result {
				Ok(check) => {
					if check.agrees {
						flow.refresh();
						// The sheet says so itself while it is open.
						if ctx.navigation.current() != Route::Accounts(ctx.route.clone()) {
							let said = outcome(&flow.feed, &check).join(" ");
							ctx.memory.update(|state| state.announce(said));
						}
					}
					Phase::Answer(check)
				}
				Err(_) => Phase::Failed,
			};
			let _ = flow.asking.try_set(false);
			let _ = flow.phase.try_set(next);
		});
	}
}

/// What was done, a sentence each.
fn outcome(feed: &BankFeed, check: &BankCheck) -> Vec<String> {
	let amount = |minor| budget_amount(minor, &feed.currency_code);
	let mut said = vec![En.bank_check_agrees(&feed.name)];
	if check.adjustment_minor != 0 {
		said.push(En.bank_check_adjusted(&amount(check.adjustment_minor)));
	}
	said.push(En.bank_check_locked(check.reconciled_count));
	if check.left_open_count > 0 {
		said.push(En.bank_check_left_open(check.left_open_count));
	}
	if check.pending_minor != 0 {
		said.push(En.bank_check_pending(&amount(check.pending_minor)));
	}
	said
}

/// The sheet for an account its bank updates. `None` for any other account,
/// or once the person asks to go by a statement.
pub(in crate::components::account_register) fn sheet(ledger: &Ledger) -> Option<Element> {
	let ctx = &ledger.ctx;
	let banks = Banks::current(ctx);
	let feed = banks
		.feed(&ledger.account)
		.filter(|feed| feed.link.is_some())?;
	let key = (ctx.session.generation(), &ledger.account.id, "bank-check");
	let flow = Check {
		ledger: ledger.clone(),
		banks,
		feed,
		phase: remember_keyed(&key, Phase::default),
		asking: remember_keyed(&key, || false),
	};
	remember_keyed(&key, || {
		flow.update();
		true
	});
	let phase = flow.phase.get();
	if phase == Phase::Statement {
		return None;
	}
	let close = ctx.clone();
	let close_button = ctx.clone();
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(calm::sheet_title("Reconcile"))
		.child(
			ledger_layout::icon_button("Close reconcile", Icon::Close)
				.on_press(move || close_button.close_sheet()),
		);
	let bank = flow.feed.name.clone();
	let mut actions = View().class("gap-2");
	let body = match &phase {
		Phase::Updating => calm::status(&*En.bank_check_updating(&bank)),
		Phase::Comparing => calm::status(&*En.bank_check_comparing(&bank)),
		Phase::NoUpdate | Phase::Failed => {
			let (again, statement, last) = (flow.clone(), flow.phase, flow.clone());
			let ended = flow.feed.link == Some(Health::Ended);
			actions = actions
				.children(if ended {
					remedy(ctx, banks, &flow.feed, false)
				} else {
					Some(SketchPrimary(En.bank_check_again()).on_press(move || again.update()))
				})
				.children(
					(phase == Phase::NoUpdate && flow.feed.balance_minor.is_some()).then(|| {
						calm::action(En.bank_check_last()).on_press(move || last.compare(None))
					}),
				)
				.child(
					calm::action(En.bank_check_statement())
						.on_press(move || statement.set(Phase::Statement)),
				);
			Alert(match (&phase, ended) {
				(Phase::Failed, _) => En.bank_check_failed().to_owned(),
				(_, true) => standing(banks, &flow.feed),
				_ => En.bank_check_no_update(&bank),
			})
			.class("text-base")
		}
		Phase::Answer(check) if check.agrees => {
			let review = (check.left_open_count > 0)
				.then(|| review(&flow))
				.flatten();
			let done = if review.is_some() {
				calm::action("Done")
			} else {
				SketchPrimary("Done")
			};
			let close = ctx.clone();
			actions = actions
				.children(review)
				.child(done.on_press(move || close.close_sheet()));
			View()
				.role(leptoskit::native::Role::Status)
				.test_id("bank-check-agrees")
				.class("gap-1")
				.children(outcome(&flow.feed, check).into_iter().enumerate().map(
					|(index, line)| {
						Text(line).class(if index == 0 {
							"text-lg font-semibold"
						} else {
							"text-base"
						})
					},
				))
		}
		Phase::Answer(check) => {
			actions = actions.child(choices(&flow, check));
			difference(&flow.feed, check)
		}
		Phase::Statement => return None,
	};
	Some(ledger_layout::sheet(
		"Reconcile",
		"bank-check-sheet",
		ledger_layout::Form::Full,
		ledger_layout::Parts::new(ledger_layout::pane(body))
			.header(header)
			.footer(actions),
		move || close.close_sheet(),
	))
}

fn figure(label: &str, amount: String) -> Element {
	View()
		.class("relative min-h-9 flex-row items-center justify-between gap-3")
		.child(calm::row_rule(calm::Rule::Light))
		.child(Text(label.to_owned()).class("min-w-0 text-base"))
		.child(
			Text(amount)
				.class(crate::theme::FIGURES)
				.class("shrink-0 text-base font-semibold"),
		)
}

/// Both balances, the difference, and what is likely behind it.
fn difference(feed: &BankFeed, check: &BankCheck) -> Element {
	let amount = |minor| budget_amount(minor, &feed.currency_code);
	let mut body = View()
		.class("gap-3")
		.test_id("bank-check-differs")
		.child(calm::headline(
			En.bank_check_difference(),
			&amount(check.difference_minor),
		))
		.child(
			View()
				.child(figure(
					&En.bank_link_says(&feed.name),
					amount(check.bank_minor),
				))
				.child(figure(En.bank_check_here(), amount(check.account_minor))),
		);
	if !check.gaps.is_empty() {
		body = body
			.child(calm::section_heading(En.bank_check_likely()))
			.child(
				View().role(leptoskit::native::Role::List).children(
					check
						.gaps
						.iter()
						.filter_map(|gap| behind(gap, &amount(gap.effect_minor))),
				),
			);
	}
	body.children((check.more > 0).then(|| Text(En.bank_check_more(check.more)).class("text-sm")))
		.children((check.unexplained_minor != 0).then(|| {
			Text(En.bank_check_unexplained(&amount(check.unexplained_minor))).class("text-base")
		}))
}

fn behind(gap: &BankGap, amount: &str) -> Option<Element> {
	let why = match gap.kind {
		Kind::Waiting => En.bank_check_waiting(),
		Kind::OnlyHere => En.bank_check_only_here(),
		Kind::Amount => En.bank_check_amount(),
		Kind::LeftOut => En.bank_check_left_out(),
		Kind::Other => return None,
	};
	let day = display_date(&gap.date);
	Some(
		View()
			.role(leptoskit::native::Role::ListItem)
			.class("relative min-h-14 flex-row items-center gap-3 py-2")
			.child(calm::row_rule(calm::Rule::Light))
			.child(
				View()
					.class("min-w-0 flex-1")
					.child(Text(gap.description.clone()).class("text-base font-semibold"))
					.child(
						Text(format!("{day} · {why}"))
							.class("text-sm")
							.class(TEXT_INK_2),
					),
			)
			.child(
				Text(amount.to_owned())
					.class(crate::theme::FIGURES)
					.class("shrink-0 text-base"),
			),
	)
}

/// Leads to the payments that wait for the person, when any do.
fn review(flow: &Check) -> Option<Element> {
	let ctx = flow.ledger.ctx.clone();
	let route = ctx.route.clone().with_sheet(DETAILS);
	let waiting = flow.feed.to_review;
	(waiting > 0).then(|| {
		SketchPrimary(En.bank_line_review(waiting))
			.test_id("bank-check-review")
			.on_press(move || ctx.navigation.replace(route.clone()))
	})
}

/// What the person can do about a difference.
fn choices(flow: &Check, check: &BankCheck) -> Element {
	let amount = budget_amount(check.difference_minor, &flow.feed.currency_code);
	let (asking, minor) = (flow.asking, check.difference_minor);
	if asking.get() {
		let flow = flow.clone();
		return View()
			.class("gap-2")
			.child(Text(En.bank_check_adjust_ask(&amount)).class("text-base"))
			.child(
				SketchPrimary(En.bank_check_adjust_yes())
					.on_press(move || flow.compare(Some(minor))),
			)
			.child(calm::action(En.bank_check_adjust_no()).on_press(move || asking.set(false)));
	}
	let (again, phase) = (flow.clone(), flow.phase);
	let waits = check.gaps.iter().any(|gap| gap.kind == Kind::Waiting);
	View()
		.class("gap-2")
		.children(waits.then(|| review(flow)).flatten())
		.child(calm::action(En.bank_check_again()).on_press(move || again.update()))
		.child(calm::action(En.bank_check_adjust(&amount)).on_press(move || asking.set(true)))
		.child(
			calm::action(En.bank_check_statement()).on_press(move || phase.set(Phase::Statement)),
		)
}
