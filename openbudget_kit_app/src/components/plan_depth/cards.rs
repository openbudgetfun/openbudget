//! Credit card payments on the Plan, as the earlier app drew them: each open
//! card's spending in the month on show and what it owes, each in the card's
//! own currency. Nothing is added across cards, so no amounts in different
//! currencies are ever summed.
//!
//! The server's month has no card payment categories (its credit
//! overspending is not split out), so, like the earlier app, this reads the
//! card accounts and their transactions directly.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::Account;
use openbudget_api::BudgetMonth;
use openbudget_api::TransactionQuery;
use openbudget_api::TransactionView;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::Read;
use super::reads_depth;
use crate::components::balances::budget_amount;
use crate::components::calm;
use crate::remember_keyed;
use crate::routes::Navigation;
use crate::routes::budgets::entity_id::plan::month_date;
use crate::services::budget_accounts::AccountsState;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::FIGURES;
use crate::theme::TEXT_INK_2;

/// The most transaction pages read for one card in one month.
const PAGES: usize = 25;

/// One card in the section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Card {
	pub(crate) id: String,
	pub(crate) name: String,
	pub(crate) currency: String,
	/// The month's spending on the card, positive, in its own currency.
	pub(crate) spent_minor: i64,
	/// What the card owes: the size of its balance.
	pub(crate) owed_minor: i64,
}

/// The open credit card accounts, in the order the account list has them.
pub(crate) fn open_cards(accounts: &[Account]) -> Vec<&Account> {
	accounts
		.iter()
		.filter(|account| {
			account.kind == "creditCard" && account.closed_at.is_none() && account.id.is_some()
		})
		.collect()
}

/// What the card spent: every outflow's size added up, as the earlier app
/// did. Payments into the card are inflows and are left out.
pub(crate) fn spent(items: &[TransactionView]) -> i64 {
	items
		.iter()
		.map(|view| view.transaction.amount_minor)
		.filter(|minor| *minor < 0)
		.map(|minor| i64::try_from(minor.unsigned_abs()).unwrap_or(i64::MAX))
		.fold(0_i64, i64::saturating_add)
}

/// The first and last calendar day of `month`, as the register query
/// takes them.
fn range(month: i32) -> Option<(String, String)> {
	let first = month_date(month)?;
	let last = first
		.checked_add_months(chrono::Months::new(1))?
		.pred_opt()?;
	Some((
		format!("{}T00:00:00.000Z", first.format("%Y-%m-%d")),
		format!("{}T00:00:00.000Z", last.format("%Y-%m-%d")),
	))
}

async fn read(
	session: Session,
	entity: String,
	month: i32,
	cards: Vec<Account>,
) -> Result<Vec<Card>, ()> {
	let (from, to) = range(month).ok_or(())?;
	let mut out = Vec::with_capacity(cards.len());
	for card in cards {
		let id = card.id.clone().ok_or(())?;
		let mut items = Vec::new();
		let mut cursor = None;
		for _ in 0..PAGES {
			let mut query = TransactionQuery::new(entity.clone());
			query.account_id = Some(id.clone());
			query.from_date = Some(from.clone());
			query.to_date = Some(to.clone());
			query.limit = 200;
			query.cursor = cursor.clone();
			let page = session
				.request(move |client, token| {
					let query = query.clone();
					async move { client.list_transactions(&token, &query).await }
				})
				.await
				.map_err(drop)?;
			items.extend(
				page.items
					.into_iter()
					.filter(|view| view.transaction.account_id == id),
			);
			cursor = page.next_cursor;
			if cursor.is_none() {
				break;
			}
		}
		out.push(Card {
			id,
			name: card.name,
			currency: card.currency_code,
			spent_minor: spent(&items),
			owed_minor: i64::try_from(card.balance_minor.unsigned_abs()).unwrap_or(i64::MAX),
		});
	}
	Ok(out)
}

/// The section, once there are cards to show. It loads on its own: a failed
/// read shows its own retry and leaves the rest of the Plan alone.
pub(crate) fn section(
	session: &Session,
	navigation: &Navigation,
	month: &BudgetMonth,
) -> Option<Element> {
	if !reads_depth() {
		return None;
	}
	let accounts = BudgetAccounts::for_budget(session, &month.entity_id);
	accounts.ensure(session, navigation, &month.entity_id);
	let AccountsState::Ready(accounts) = accounts.state() else {
		return None;
	};
	let cards: Vec<Account> = open_cards(&accounts).into_iter().cloned().collect();
	if cards.is_empty() {
		return None;
	}
	// The balances are part of the key, so a card whose balance changed is
	// read again with it.
	let signature: Vec<(String, i64)> = cards
		.iter()
		.map(|card| (card.id.clone().unwrap_or_default(), card.balance_minor))
		.collect();
	let state = remember_keyed(
		&(
			session.generation(),
			&month.entity_id,
			month.month,
			&signature,
			"plan-cards",
		),
		Read::<std::sync::Arc<Vec<Card>>>::default,
	);
	let load = {
		let session = session.clone();
		let entity = month.entity_id.clone();
		let shown = month.month;
		move || {
			state.set(Read::Reading);
			let (session, entity, cards) = (session.clone(), entity.clone(), cards.clone());
			tasks::spawn(async move {
				let result = read(session, entity, shown, cards).await;
				let _ = state.try_set(match result {
					Ok(cards) => Read::Done(std::sync::Arc::new(cards)),
					Err(()) => Read::Failed,
				});
			});
		}
	};
	if matches!(state.get_untracked(), Read::Unread) {
		load();
	}
	let body = match state.get() {
		Read::Unread | Read::Reading => return None,
		Read::Failed => calm::error_retry(En.plan_credit_failed(), load),
		Read::Done(cards) => {
			View()
				.role(Role::List)
				.aria_label(En.plan_credit_title())
				.children(cards.iter().map(|card| {
					let owed = budget_amount(card.owed_minor, &card.currency);
					let spent = budget_amount(card.spent_minor, &card.currency);
					View()
						.role(Role::ListItem)
						.aria_label(En.plan_credit_named(&card.name, &owed, &spent))
						.test_id("plan-credit-card")
						.class("flex-row flex-wrap items-center justify-between gap-x-3 py-1")
						.child(
							View()
								.aria_hidden(true)
								.class("min-w-0 shrink flex-row flex-wrap items-center gap-x-2")
								.child(Text(card.name.clone()).class("max-w-full text-base font-semibold"))
								.child(
									Text(En.plan_credit_owes(&owed))
										.class("max-w-full text-sm")
										.class(TEXT_INK_2),
								),
						)
						.child(
							Text(En.plan_credit_spent(&spent))
								.aria_hidden(true)
								.class(FIGURES)
								.class("max-w-full shrink-0 text-sm"),
						)
				}))
		}
	};
	Some(
		View()
			.test_id("plan-credit-cards")
			.class("shrink-0 gap-1 rounded-lg border px-3 py-2")
			.class(crate::theme::BORDER_CONTROL)
			.child(
				Heading(2, En.plan_credit_title())
					.class("text-sm font-semibold")
					.class(TEXT_INK_2),
			)
			.child(body),
	)
}
