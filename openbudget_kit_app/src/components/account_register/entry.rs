//! One draft for the register's sheet and inline transaction entry.

use std::sync::Arc;

use chrono::Datelike;
use leptoskit::native::EventOutcome;
use leptoskit::native::FocusRequest;
use leptoskit::native::KeyPress;
use leptoskit::native::NativeEventSlot;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::Account;
use openbudget_api::BudgetMonth;
use openbudget_api::FxQuoteView;
use openbudget_api::Transaction;
use openbudget_api::TransactionInput;
use openbudget_api::TransactionLineInput;
use openbudget_api::TransactionStatus;
use openbudget_api::TransactionView;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::changes::Change;
use super::changes::Mutation;
use super::table::Ledger;
use super::table::{self};
use crate::components::sketch::NumberLook;
use openbudget_money::Sign;
use crate::components::amount_pad;
use crate::components::number_field;
use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use crate::components::balances::budget_amount;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::services::budget_accounts::AccountsState;
use crate::services::register;
use crate::services::tasks;
use crate::theme::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Draft {
	account: Option<String>,
	amount: String,
	inflow: bool,
	payee: String,
	payee_id: Option<String>,
	category: Option<String>,
	memo: String,
	date: String,
	splits: Vec<Split>,
	/// Whether the category came from the payee's rule, said beside it
	/// until someone picks another.
	ruled: bool,
	/// A rate typed for a foreign-currency entry, empty for the quote.
	fx_rate: String,
	/// Whether the rate field is open.
	fx_open: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Split {
	category: Option<String>,
	amount: String,
}

pub(super) fn amount(value: &str, currency: &str) -> Option<i64> {
	number_field::amount(
		value,
		openbudget_money::currency_decimals_for_code(currency),
		false,
	)
}

fn split_sum(splits: &[Split], currency: &str) -> Option<i64> {
	splits.iter().try_fold(0i64, |sum, line| {
		let value = amount(&line.amount, currency).filter(|value| *value > 0)?;
		sum.checked_add(value)
	})
}

/// The reason Save is unavailable, shown once someone has started: an
/// untouched form only dims its Save button (which still carries the reason
/// for assistive technology) instead of greeting people with a complaint.
fn shown(reason: &Option<String>, draft: &Draft) -> Option<String> {
	reason.clone().filter(|_| !draft.amount.is_empty())
}

fn input(
	draft: &Draft,
	account: &Account,
	day: &str,
	has_categories: bool,
) -> Result<TransactionInput, String> {
	let currency = &account.currency_code;
	let Some(value) = amount(&draft.amount, currency).filter(|value| *value > 0) else {
		return Err(if draft.amount.is_empty() {
			"Type an amount first.".into()
		} else {
			format!("Enter a valid amount in {currency}.")
		});
	};
	let Some(date) = table::date(day) else {
		return Err("Enter a date in YYYY-MM-DD format.".into());
	};
	let Some(id) = account.id.clone() else {
		return Err("Choose an account.".into());
	};
	let payee = draft.payee.trim();
	let total = if draft.inflow { value } else { -value };
	let lines = if draft.inflow || !account.on_budget || !has_categories {
		Vec::new()
	} else if !draft.splits.is_empty() {
		let Some(sum) = split_sum(&draft.splits, currency) else {
			return Err("Enter an amount on each split line.".into());
		};
		if sum != value {
			return Err(format!(
				"The split lines add up to {}; the total is {}.",
				budget_amount(sum, currency),
				budget_amount(value, currency)
			));
		}
		if draft.splits.iter().any(|line| line.category.is_none()) {
			return Err("Choose a category on each split line.".into());
		}
		draft
			.splits
			.iter()
			.filter_map(|line| {
				amount(&line.amount, currency)
					.map(|value| TransactionLineInput::new(-value, line.category.clone()))
			})
			.collect()
	} else if let Some(category) = &draft.category {
		vec![TransactionLineInput::new(total, Some(category.clone()))]
	} else {
		Vec::new()
	};
	let description = if payee.is_empty() {
		if draft.inflow { "Income" } else { "Spending" }
	} else {
		payee
	};
	let mut input =
		TransactionInput::new(id, table::wire_day(date), total, description.into(), lines);
	input.payee_id = draft.payee_id.clone();
	input.payee_name = (input.payee_id.is_none() && !payee.is_empty()).then(|| payee.to_owned());
	input.memo = (!draft.memo.trim().is_empty()).then(|| draft.memo.trim().into());
	Ok(input)
}

/// One entry read from a sentence, which Jot adds on its own or hands to
/// the form: the same fields the form would have filled in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HandOver {
	pub(crate) account: String,
	/// The amount in the account's minor units, above zero.
	pub(crate) minor: i64,
	pub(crate) currency: String,
	pub(crate) inflow: bool,
	pub(crate) payee: String,
	pub(crate) payee_id: Option<String>,
	pub(crate) category: Option<String>,
	pub(crate) date: chrono::NaiveDate,
}

impl Draft {
	pub(super) fn from_hand_over(entry: &HandOver) -> Self {
		Self {
			account: Some(entry.account.clone()),
			amount: openbudget_money::format_minor_units(
				entry.minor,
				openbudget_money::currency_decimals_for_code(&entry.currency),
			),
			inflow: entry.inflow,
			payee: entry.payee.clone(),
			payee_id: entry.payee_id.clone(),
			category: if entry.inflow {
				None
			} else {
				entry.category.clone()
			},
			memo: String::new(),
			date: entry.date.to_string(),
			splits: Vec::new(),
			ruled: false,
			fx_rate: String::new(),
			fx_open: false,
		}
	}
}

/// The transaction `entry` records in `account`, built exactly as the form
/// builds one, or why it cannot be.
pub(crate) fn hand_over_input(
	entry: &HandOver,
	account: &Account,
	has_categories: bool,
) -> Result<TransactionInput, String> {
	let draft = Draft::from_hand_over(entry);
	input(&draft, account, &draft.date, has_categories)
}

#[cfg(test)]
thread_local! {
	/// Tests that answer the payees' year opt in; the rest never see it.
	pub(crate) static READS_PAYEE_SIDES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the sheet asks which way each payee's money usually goes.
fn reads_payee_sides() -> bool {
	#[cfg(test)]
	return READS_PAYEE_SIDES.get();
	#[cfg(not(test))]
	true
}

#[derive(Clone)]
struct Entry {
	ledger: Ledger,
	intent: register::Intent,
	account: Arc<Account>,
	month: Option<Arc<BudgetMonth>>,
	quote: Option<Arc<FxQuoteView>>,
	payees: Arc<Vec<(String, String)>>,
	/// Which payees mostly take money and which mostly send it, from the
	/// year so far, so a spend suggests shops and a receipt suggests payers.
	sides: Arc<std::collections::HashMap<String, (usize, bool)>>,
	day: String,
	picker: RwSignal<Option<Picker>>,
	advanced: RwSignal<bool>,
	calendar: crate::components::calendar::DatePicker,
	restored: bool,
	first_field: FocusRequest,
	payee_open: RwSignal<bool>,
	choice_cursor: RwSignal<usize>,
	category_focus: FocusRequest,
	keypad_open: RwSignal<bool>,
	editing_payee: RwSignal<bool>,
	payee_focus: FocusRequest,
	account_focus: FocusRequest,
	money_focus: [FocusRequest; 2],
	split_focus: FocusRequest,
	last_split: RwSignal<Option<usize>>,
	/// The last duplicate check: its account, date and amount, and how many
	/// rows the server found.
	duplicate: RwSignal<Option<((String, String, i64), usize)>>,
}

struct BalancePreview<'a> {
	category: &'a str,
	before: i64,
	after: i64,
	currency: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Picker {
	Category(Option<usize>),
	Account,
}

impl Entry {
	fn has_categories(&self) -> bool {
		self.month
			.as_ref()
			.is_none_or(|month| month.envelopes.iter().any(|row| !row.envelope.is_hidden))
	}

	fn change(&self, edit: impl FnOnce(&mut Draft)) {
		if self.ledger.creates().review().is_some() {
			return;
		}
		self.ledger
			.ctx
			.memory
			.update(|state| edit(&mut state.draft));
	}

	fn draft(&self) -> Draft {
		self.ledger.ctx.memory.with(|state| state.draft.clone())
	}

	fn typed_payee(&self, text: &str) {
		self.change(|draft| {
			draft.payee = text.to_owned();
			draft.payee_id = None;
			draft.ruled = false;
		});
	}

	fn pick_payee(&self, id: &str, name: &str) {
		let local = self
			.ledger
			.rows()
			.iter()
			.find(|row| {
				row.transaction.payee_id.as_deref() == Some(id) && row.transaction.amount_minor < 0
			})
			.cloned();
		self.change(|draft| {
			draft.payee = name.to_owned();
			draft.payee_id = Some(id.to_owned());
		});
		self.keypad_open.set(false);
		if self.editing_payee.get_untracked() {
			self.payee_focus.request();
		}
		self.editing_payee.set(false);
		let ledger = self.ledger.clone();
		let active_currency = self.account.currency_code.clone();
		let chosen_account = self
			.draft()
			.account
			.or_else(|| self.ledger.ctx.route.initial_account_id.clone());
		let id = id.to_owned();
		let generation = ledger.ctx.session.generation();
		let accounts = match ledger.ctx.accounts.state() {
			AccountsState::Ready(accounts) => accounts,
			_ => Vec::new(),
		};
		tasks::spawn(async move {
			let entity = ledger.ctx.route.entity_id.clone();
			let mut query = openbudget_api::TransactionQuery::new(&entity);
			query.payee_id = Some(id.clone());
			query.account_id.clone_from(&chosen_account);
			query.limit = 10;
			// A payee's enabled rule decides its category before the last
			// one used does, as the server's own rule would on save.
			let (ruled, category, recent) = futures::join!(
				ledger.ctx.session.request(|client, token| {
					let (entity, payee) = (entity.clone(), id.clone());
					async move { client.find_matching_envelope(&token, &entity, &payee).await }
				}),
				ledger.ctx.session.request(|client, token| {
					let (entity, payee) = (entity.clone(), id.clone());
					async move { client.last_used_envelope_id(&token, &entity, &payee).await }
				}),
				ledger.ctx.session.request(|client, token| {
					let query = query.clone();
					async move { client.list_transactions(&token, &query).await }
				}),
			);
			if ledger.ctx.session.generation() != generation {
				return;
			}
			let recent = recent
				.ok()
				.and_then(|page| {
					page.items.into_iter().find(|row| {
						row.transaction.payee_id.as_ref() == Some(&id)
							&& chosen_account
								.as_ref()
								.is_none_or(|account| &row.transaction.account_id == account)
							&& row.transfer_peer.is_none()
							&& row.transaction.amount_minor < 0
					})
				})
				.or(local);
			ledger.ctx.memory.update(|state| {
				if state.creates.blocked().is_some() {
					return;
				}
				let draft = &mut state.draft;
				if draft.payee_id.as_ref() != Some(&id) || draft.inflow {
					return;
				}
				if draft.category.is_none() {
					if let Ok(Some(category)) = ruled {
						draft.category = Some(category);
						draft.ruled = true;
					} else if let Ok(Some(category)) = category {
						draft.category = Some(category);
					}
				}
				if let Some(recent) = recent {
					let account_id = &recent.transaction.account_id;
					let currency = &recent.account_currency_code;
					let remembered = accounts.iter().any(|account| {
						account.id.as_ref() == Some(account_id)
							&& register::is_writable(account, &entity)
					});
					if chosen_account.is_none()
						&& draft.account.is_none()
						&& remembered
						&& (draft.amount.is_empty() || *currency == active_currency)
					{
						draft.account = Some(account_id.clone());
					}
					if draft.amount.is_empty()
						&& draft
							.account
							.as_ref()
							.is_none_or(|chosen| chosen == account_id)
						&& (remembered || *currency == active_currency)
					{
						draft.amount = openbudget_money::format_minor_units(
							recent.transaction.amount_minor.saturating_abs(),
							openbudget_money::currency_decimals_for_code(currency),
						);
					}
				}
			});
		});
	}

	/// The transaction the draft makes, with the rate typed for a
	/// foreign-currency entry when there is one.
	fn build(&self, draft: &Draft) -> Result<TransactionInput, String> {
		let mut input = input(draft, &self.account, &self.day, self.has_categories())?;
		let typed = typed_rate(draft);
		if self.foreign() && draft.fx_open && !typed.is_empty() {
			if !valid_rate(&typed) {
				return Err(En.register_fx_invalid().to_owned());
			}
			input.fx_rate = Some(typed);
		}
		Ok(input)
	}

	/// Whether the account's currency differs from the budget's, so the
	/// entry is converted.
	fn foreign(&self) -> bool {
		self.month
			.as_ref()
			.is_some_and(|month| month.currency_code != self.account.currency_code)
	}

	/// The rate the entry converts at: the one typed, when it is valid,
	/// otherwise the stored quote's.
	fn rate(&self) -> Option<(String, bool)> {
		let draft = self.draft();
		let typed = typed_rate(&draft);
		if draft.fx_open && valid_rate(&typed) {
			return Some((typed, true));
		}
		self.quote.as_ref().map(|quote| (quote.rate.clone(), false))
	}

	/// Other transactions in this account for the same amount within three
	/// days of the entry's date, as the server finds them: a warning only,
	/// since a repeated purchase is often real. It is asked once a payee or
	/// a category is in, as the earlier app asked on leaving the amount,
	/// rather than for every digit typed.
	fn duplicates(&self) -> Option<Element> {
		let draft = self.draft();
		if draft.payee.trim().is_empty() && draft.category.is_none() {
			return None;
		}
		let input = self.build(&draft).ok()?;
		if input.amount_minor == 0 {
			return None;
		}
		// Kept for the whole form, since the category picker replaces it
		// for a moment and would otherwise ask again on its return.
		let key = (
			input.account_id.clone(),
			input.date.clone(),
			input.amount_minor,
		);
		let found = self.duplicate;
		if found.with_untracked(|found| found.as_ref().map(|(seen, _)| seen) != Some(&key)) {
			found.set(Some((key.clone(), 0)));
			let session = self.ledger.ctx.session.clone();
			tasks::spawn(async move {
				let (account, date, minor) = key.clone();
				let result = session
					.request(move |client, token| {
						let (account, date) = (account.clone(), date.clone());
						async move { client.find_duplicates(&token, &account, &date, minor).await }
					})
					.await;
				if let Ok(rows) = result
					&& found.try_with_untracked(|found| {
						found.as_ref().map(|(seen, _)| seen) == Some(&key)
					}) == Some(true)
				{
					found.set(Some((key, rows.len())));
				}
			});
		}
		let count = found.with(|found| found.as_ref().map_or(0, |(_, count)| *count));
		(count > 0).then(|| {
			Text(En.register_duplicate(count as i64))
				.test_id("register-duplicate")
				.class("text-sm")
				.class(crate::theme::TEXT_OVERSPENT_PEN)
		})
	}

	/// Says the category came from the payee's rule, until another is picked.
	fn rule_note(&self) -> Option<Element> {
		let draft = self.draft();
		(draft.ruled && draft.category.is_some() && !draft.inflow).then(|| {
			Text(En.register_rule_filled())
				.class("text-sm")
				.class(crate::theme::TEXT_INK_3)
		})
	}

	fn matching_payees(&self) -> impl Iterator<Item = &(String, String)> {
		let text = self.draft().payee.to_lowercase();
		self.payees
			.iter()
			.filter(move |(_, name)| name.to_lowercase().contains(&text))
	}

	fn consequence(&self, input: &TransactionInput) -> Option<BalancePreview<'_>> {
		let month = self.month.as_ref()?;
		let line = input.lines.first()?;
		let envelope = month
			.envelopes
			.iter()
			.find(|row| row.envelope.id == line.envelope_id)?;
		let amount = self.base_minor(line.amount_minor)?;
		Some(BalancePreview {
			category: &envelope.envelope.name,
			before: envelope.available_minor,
			after: envelope.available_minor.checked_add(amount)?,
			currency: &month.currency_code,
		})
	}

	fn base_minor(&self, value: i64) -> Option<i64> {
		let budget = &self.month.as_ref()?.currency_code;
		let account = &self.account.currency_code;
		if account == budget {
			return Some(value);
		}
		let (rate, _) = self.rate()?;
		openbudget_money::convert_minor_units(
			value,
			&rate,
			openbudget_money::currency_decimals_for_code(account),
			openbudget_money::currency_decimals_for_code(budget),
		)
	}

	fn save(&self, another: bool) {
		let draft = self.draft();
		if self.picker.try_get_untracked().is_none()
			|| (!draft.date.is_empty() && self.day != draft.date)
			|| draft
				.account
				.as_ref()
				.is_some_and(|id| Some(id) != self.account.id.as_ref())
			|| self.ledger.creates().blocked().is_some()
		{
			return;
		}
		let Ok(input) = self.build(&draft) else {
			return;
		};
		if self.ledger.busy() {
			return;
		}
		let amount = budget_amount(
			input.amount_minor.saturating_abs(),
			&self.account.currency_code,
		);
		let mut notice = if draft.payee.trim().is_empty() {
			format!("Saved {amount}.")
		} else {
			format!("Saved {amount} at {}.", input.description)
		};
		let mut cover = None;
		if input.lines.len() == 1
			&& let Some(BalancePreview {
				category,
				after,
				currency,
				..
			}) = self.consequence(&input)
		{
			let figure = budget_amount(after.saturating_abs(), currency);
			if after < 0 {
				notice.push_str(&format!(" {category} is {figure} over."));
				cover = input.lines[0].envelope_id.as_ref().map(|id| {
					crate::routes::Plan {
						m: table::date(&self.day).map(|day| day.format("%Y-%m").to_string()),
						cat: Some(id.clone()),
						sheet: Some(format!("cover:{id}")),
						..crate::routes::Plan::new(&self.ledger.ctx.route.entity_id)
					}
				});
			} else {
				notice.push_str(&format!(" {category} has {figure} left."));
			}
		} else if self.account.id.as_deref() == Some(input.account_id.as_str()) {
			// Without a category to report, the account's balance is the
			// figure that moved.
			let after = self
				.account
				.balance_minor
				.saturating_add(input.amount_minor);
			notice.push_str(&format!(
				" {} has {}.",
				self.account.name,
				budget_amount(after, &self.account.currency_code)
			));
		}
		let preview = TransactionView {
			transaction: Transaction {
				id: Some("new-entry".into()),
				account_id: input.account_id.clone(),
				date: input.date.clone(),
				amount_minor: input.amount_minor,
				base_amount_minor: None,
				fx_rate: None,
				fx_rate_date: None,
				fx_rate_source: None,
				kind: None,
				status: Some(TransactionStatus::Uncleared),
				flag: None,
				payee_id: input.payee_id.clone(),
				description: Some(input.description.clone()),
				memo: input.memo.clone(),
				revision: 0,
				history: false,
			},
			account_currency_code: self.account.currency_code.clone(),
			account_name: self.account.name.clone(),
			payee_name: Some(input.description.clone()),
			transfer_peer: None,
			bank_category: None,
			original_amount_minor: None,
			original_currency_code: None,
			lines: Vec::new(),
			booked_journal_id: None,
			suggested_journal_id: None,
			suggested_journal_reference: None,
		};
		self.ledger.create(
			Change {
				mutation: Mutation::Create(input),
				inverse: None,
				preview: Some(preview),
				message: notice,
				submitted: Some(draft),
				cover,
			},
			&self.intent,
			another,
		);
	}

	fn payee_field(&self, inline: bool) -> Element {
		let draft = self.draft();
		let on_type = self.clone();
		let enter = self.clone();
		let open = self.payee_open;
		let cursor = self.choice_cursor;
		field("Payee", &draft.payee)
			.id("register-payee")
			.on(NativeEventSlot::Focus, move |_| {
				if inline && !open.get_untracked() {
					cursor.set(0);
					open.set(true);
				}
				EventOutcome::Unhandled
			})
			.on_change(move |text| {
				on_type.typed_payee(text);
				if inline {
					cursor.set(0);
					open.set(true);
				}
			})
			.on_key(move |key| {
				if inline {
					let count = enter.matching_payees().take(5).count();
					if key.key == "Tab" || key.key == "Escape" && open.get_untracked() {
						open.set(false);
						return if key.key == "Escape" {
							EventOutcome::Handled
						} else {
							EventOutcome::Unhandled
						};
					}
					if move_choice(key, count, open, cursor) {
						return EventOutcome::Handled;
					}
				}
				if key.key != "Enter" || key.shift || key.ctrl || key.meta {
					return EventOutcome::Unhandled;
				}
				if (!inline || open.get_untracked())
					&& let Some((id, name)) =
						enter.matching_payees().take(5).nth(cursor.get_untracked())
				{
					enter.pick_payee(id, name);
					open.set(false);
					if inline {
						enter.money_focus[0].request();
					}
					return EventOutcome::Handled;
				}
				if inline {
					enter.save(true);
					return EventOutcome::Handled;
				}
				EventOutcome::Unhandled
			})
	}

	fn inline_payee(&self) -> Element {
		let options = self
			.matching_payees()
			.take(5)
			.enumerate()
			.map(|(index, (id, name))| {
				let (id, name) = (id.clone(), name.clone());
				let entry = self.clone();
				Pressable(name.clone())
					.tab_index(-1)
					.class("min-h-9 justify-center px-3 text-sm")
					.class(tone_class(
						"bg",
						if self.choice_cursor.get() == index {
							SELECT
						} else {
							PAPER
						},
					))
					.child(Text(name.clone()).class("truncate"))
					.on_press(move || {
						entry.pick_payee(&id, &name);
						entry.payee_open.set(false);
					})
			})
			.collect::<Vec<_>>();
		View()
			.class("relative")
			.class(table::PAYEE)
			.child(self.payee_field(true).focus_on(self.payee_focus))
			.children((self.payee_open.get() && !options.is_empty()).then(|| {
				let height = options.len().min(4) as f32 * 2.25;
				dropdown("Payee suggestions", View().children(options), height)
			}))
	}

	fn payee_choices(&self) -> Element {
		let draft = self.draft();
		if draft.payee_id.is_some() {
			return View();
		}
		// With the keypad up there is room for one row of payees, so the
		// rows under them stay in view.
		let room = if self.keypad_open.get() { 3 } else { 5 };
		// Payees who mostly pay in come first for money received and are
		// left out for money spent; the most used come first either way.
		let mut matching: Vec<_> = self
			.matching_payees()
			.filter(|(id, _)| {
				self.sides
					.get(id)
					.is_none_or(|(_, takes)| *takes == draft.inflow)
			})
			.collect();
		matching.sort_by_key(|(id, _)| {
			std::cmp::Reverse(self.sides.get(id).map_or(0, |(count, _)| *count))
		});
		let choices: Vec<_> = matching
			.into_iter()
			.take(room)
			.map(|(id, name)| {
				let (id, name) = (id.clone(), name.clone());
				let entry = self.clone();
				ledger_layout::chip(&name, name.clone(), false, None)
					.on_press(move || entry.pick_payee(&id, &name))
			})
			.collect();
		let new = (!draft.payee.trim().is_empty() && choices.is_empty())
			.then(|| Text(format!("New payee: {}", draft.payee.trim())).class("text-[0.8125rem]"));
		recent_payees(choices).children(new)
	}

	fn category_field(&self, index: Option<usize>) -> Element {
		let picker = self.picker;
		let last_split = self.last_split;
		self.category_button(index)
			.focus_on(if index.is_some() && last_split.get() == index {
				self.split_focus
			} else {
				FocusRequest::new()
			})
			.on_press(move || {
				last_split.set(index);
				picker.set(Some(Picker::Category(index)));
			})
	}

	fn category_button(&self, index: Option<usize>) -> Element {
		let draft = self.draft();
		let selected = match index {
			Some(index) => {
				draft
					.splits
					.get(index)
					.and_then(|line| line.category.as_deref())
			}
			None => draft.category.as_deref(),
		};
		let name = selected.and_then(|id| {
			self.month.as_ref().and_then(|month| {
				month
					.envelopes
					.iter()
					.find(|row| row.envelope.id.as_deref() == Some(id))
					.map(|row| row.envelope.name.clone())
			})
		});
		// Unset, the button shows a placeholder as the payee and memo fields
		// do; a narrow column keeps its chevron rather than the full prompt.
		let shown = name.clone().unwrap_or_else(|| "Category".into());
		let label = name.unwrap_or_else(|| "Choose category".into());
		Pressable(format!("Category: {label}"))
			.class(
				"min-w-0 min-h-11 min-[900px]:min-h-8 flex-row items-center justify-between gap-1 rounded-md border px-2",
			)
			.class(crate::theme::BORDER_CONTROL)
			.class(crate::theme::BG_MIST)
			.child(
				Text(shown)
					.class("min-w-0 flex-1 truncate text-sm")
					.class(tone_class(
						"text",
						if selected.is_some() { INK } else { INK_3 },
					)),
			)
			.child(
				View()
					.class("shrink-0")
					.child(Icon::Down.draw("size-4", INK_3)),
			)
	}

	fn inline_category(&self) -> Element {
		let picker = self.picker;
		let cursor = self.choice_cursor;
		let open = picker.get() == Some(Picker::Category(None));
		let entry = self.clone();
		let keys = self.clone();
		let callback = move |key: &KeyPress| {
			if key.key == "Tab" || key.key == "Escape" && open {
				picker.set(None);
				return if key.key == "Escape" {
					EventOutcome::Handled
				} else {
					EventOutcome::Unhandled
				};
			}
			let categories = keys.categories();
			if matches!(key.key.as_str(), "ArrowUp" | "ArrowDown") && !categories.is_empty() {
				if !open {
					picker.set(Some(Picker::Category(None)));
				} else {
					step_choice(key, categories.len(), cursor);
				}
				return EventOutcome::Handled;
			}
			if key.key == "Enter"
				&& open
				&& let Some((id, ..)) = categories.get(cursor.get_untracked())
			{
				keys.select_category(None, id);
				return EventOutcome::Handled;
			}
			EventOutcome::Unhandled
		};
		View()
			.class(table::CATEGORY)
			.class("relative")
			.child(
				self.category_button(None)
					.focus_on(self.category_focus)
					.aria_expanded(open)
					.on_key(callback)
					.on_press(move || {
						entry.payee_open.set(false);
						cursor.set(0);
						picker.set((!open).then_some(Picker::Category(None)));
					}),
			)
			.children(open.then(|| {
				let height = self.categories().len().clamp(1, 4) as f32 * 2.75;
				dropdown("Choose category", self.category_options(None, true), height)
			}))
	}

	fn categories(&self) -> Vec<(&str, &str, i64, &str)> {
		self.month
			.iter()
			.flat_map(|month| {
				month.envelopes.iter().filter_map(|row| {
					(!row.envelope.is_hidden).then_some((
						row.envelope.id.as_deref()?,
						row.envelope.name.as_str(),
						row.available_minor,
						month.currency_code.as_str(),
					))
				})
			})
			.collect()
	}

	fn select_category(&self, index: Option<usize>, id: &str) {
		self.change(|draft| {
			if let Some(index) = index {
				if let Some(line) = draft.splits.get_mut(index) {
					line.category = Some(id.to_owned());
				}
			} else {
				draft.category = Some(id.to_owned());
				draft.ruled = false;
			}
		});
		self.dismiss_picker(Picker::Category(index));
	}

	fn dismiss_picker(&self, picker: Picker) {
		self.picker.set(None);
		match picker {
			Picker::Account => self.account_focus.request(),
			Picker::Category(Some(_)) => self.split_focus.request(),
			Picker::Category(None) => self.category_focus.request(),
		}
	}

	fn category_options(&self, index: Option<usize>, inline: bool) -> Element {
		View().children(self.categories().into_iter().enumerate().map(
			|(rank, (id, name, minor, code))| {
				let entry = self.clone();
				let id = id.to_owned();
				let money = budget_amount(minor, code);
				let state = MoneyState::of(minor);
				let current = inline && self.choice_cursor.get() == rank;
				Pressable(format!("{name}, {money} available"))
					.tab_index(if inline { -1 } else { 0 })
					.class("relative min-h-11 flex-row items-center justify-between gap-2 px-2")
					.class(crate::theme::HOVER_BG_MIST)
					.class(tone_class("bg", if current { SELECT } else { PAPER }))
					.child(calm::row_rule(calm::Rule::Light))
					.child(Text(name.to_owned()).class("min-w-0 flex-1 text-sm"))
					.child(calm::money_marker(state, &money, "text-sm", "size-4", 33))
					.on_press(move || entry.select_category(index, &id))
			},
		))
	}

	fn picker(&self, selection: Picker) -> Element {
		let (title, choices) = match selection {
			Picker::Account => {
				let accounts = match self.ledger.ctx.accounts.state() {
					AccountsState::Ready(accounts) => accounts,
					_ => Vec::new(),
				};
				let choices: Vec<_> = accounts
					.into_iter()
					.filter(|account| {
						register::is_writable(account, &self.ledger.ctx.route.entity_id)
					})
					.map(|account| {
						let entry = self.clone();
						let name = format!("{} · {}", account.name, account.currency_code);
						calm::action(name).on_press(move || {
							entry.change(|draft| draft.account = account.id.clone());
							entry.dismiss_picker(Picker::Account);
						})
					})
					.collect();
				("Choose account", choices)
			}
			Picker::Category(index) => {
				("Choose category", vec![self.category_options(index, false)])
			}
		};
		View()
			.class("gap-2")
			.child(
				View()
					.class("flex-row items-center justify-between")
					.child(Heading(2, title).class(DISPLAY).class("text-lg"))
					.child(
						ledger_layout::icon_button("Back to transaction", Icon::Left).on_press({
							let entry = self.clone();
							move || entry.dismiss_picker(selection)
						}),
					),
			)
			.children(choices)
	}

	fn amount_field(&self, inflow: bool, label: &str) -> Element {
		let draft = self.draft();
		let entry = self.clone();
		let text = if draft.inflow == inflow {
			draft.amount.as_str()
		} else {
			""
		};
		let focus = self.money_focus[usize::from(inflow)];
		NumberField::of(
			&("entry-amount", inflow),
			Kind::money(&self.account.currency_code, Sign::Unsigned),
			text,
			move |text| {
				entry.change(|draft| {
					draft.amount = text;
					draft.inflow = inflow;
				})
			},
		)
		.cell(label, text, label, None, |input| {
			input
				.focus_on(focus)
				.on(NativeEventSlot::Focus, amount_caret)
				.class("text-end")
		})
	}

	fn date_button(&self, picker: crate::components::calendar::DatePicker) -> Element {
		let day = table::date(&self.day).or_else(|| crate::services::entity_today("UTC"));
		let name = calm_forms::display_date(&self.day);
		let value = if self.day == crate::services::initial_date() {
			"Today"
		} else {
			&name
		};
		let keypad = self.keypad_open;
		phone_picker("Date", value, Text(value.to_owned()).class("text-sm"))
			.aria_label(format!("Date: {name}"))
			.focus_on(picker.focus())
			.on_press(move || {
				if let Some(day) = day {
					keypad.set(false);
					picker.open(day);
				}
			})
	}

	fn inline_date(&self) -> Element {
		let date = table::date(&self.day);
		let calendar = self.calendar;
		let value = date.map_or_else(
			|| "Date".into(),
			|day| crate::components::calendar::day_month(day),
		);
		let money = self.clone();
		// Boxed like the fields beside it, so the row reads as one form.
		Pressable(format!("Date: {}", calm_forms::display_date(&self.day)))
			.class(table::DATE)
			.class("min-h-9 min-[900px]:min-h-8 justify-center rounded-md border px-2")
			.class(crate::theme::BORDER_CONTROL)
			.class(crate::theme::BG_PAPER)
			.focus_on(self.first_field)
			.child(Text(value).class("text-sm"))
			.on_key(move |key| {
				if !key.ctrl
					&& !key.meta
					&& !key.alt
					&& key.key.len() == 1
					&& key.key.as_bytes()[0].is_ascii_digit()
				{
					money.change(|draft| {
						draft.inflow = false;
						draft.amount.clone_from(&key.key);
					});
					money.money_focus[0].request();
					return EventOutcome::Handled;
				}
				EventOutcome::Unhandled
			})
			.on_press(move || {
				if let Some(day) = date {
					calendar.open(day);
				}
			})
	}

	fn memo_field(&self) -> Element {
		let entry = self.clone();
		field("Memo", &self.draft().memo).on_change(move |text| {
			entry.change(|draft| draft.memo = text.to_owned());
		})
	}

	fn warning(&self, inline: bool) -> Option<Element> {
		let draft = self.draft();
		let value = self.build(&draft).ok()?;
		if value.lines.len() != 1 {
			return None;
		}
		let BalancePreview {
			category,
			before,
			after,
			currency,
		} = self.consequence(&value)?;
		Some(if after < 0 {
			Text(format!(
				"This puts {category} {} over. You can save it and cover it straight after.",
				budget_amount(after.saturating_abs(), currency)
			))
			.class("text-sm")
			.class(crate::theme::TEXT_OVERSPENT_PEN)
		} else if !inline {
			// The change is drawn in the figure face, which has the arrow;
			// Noto does not.
			View()
				.class("flex-row flex-wrap items-center gap-x-1")
				.child(
					Text(category.to_owned())
						.class("text-sm")
						.class(crate::theme::TEXT_INK_3),
				)
				.child(
					Text(format!(
						"{} → {}",
						budget_amount(before, currency),
						budget_amount(after, currency)
					))
					.class("font-[var(--figures)] text-sm")
					.class(crate::theme::TEXT_INK_3),
				)
		} else {
			return None;
		})
	}

	fn conversion(&self) -> Option<Element> {
		let month = self.month.as_ref()?;
		let account = &self.account.currency_code;
		if month.currency_code == *account {
			return None;
		}
		let draft = self.draft();
		let converted = amount(&draft.amount, account).and_then(|minor| self.base_minor(minor));
		let label = match (self.rate(), self.quote.as_ref(), converted) {
			(Some((rate, true)), _, Some(converted)) => {
				format!(
					"{} · {} · {}",
					En.register_fx_approx(&budget_amount(converted, &month.currency_code)),
					En.register_fx_line(account, &rate, &month.currency_code),
					En.register_fx_manual()
				)
			}
			(Some(_), Some(quote), Some(converted)) => {
				format!(
					"About {} · 1 {} = {} {} · {} rate from {}",
					budget_amount(converted, &month.currency_code),
					account,
					quote.rate,
					month.currency_code,
					quote.source,
					calm_forms::display_date(&quote.rate_date)
				)
			}
			_ => {
				format!(
					"Entered in {account}. The conversion will use the rate recorded by the server."
				)
			}
		};
		let entry = self.clone();
		let quoted = self.quote.as_ref().map(|quote| quote.rate.clone());
		let manual = if draft.fx_open {
			let typing = self.clone();
			let reset = self.clone();
			let typed = typed_rate(&draft);
			let problem = (!typed.is_empty() && !valid_rate(&typed))
				.then(|| calm::disabled_reason(En.register_fx_invalid()));
			View()
				.class("gap-1")
				.child(
					NumberField::of(
						&"register-fx-rate",
						rate_kind(),
						&draft.fx_rate,
						move |text| typing.change(|draft| draft.fx_rate = text),
					)
					.test_id("register-fx-rate")
					.field(
						En.register_fx_rate(),
						NumberLook::plain(61),
						&draft.fx_rate,
						&En.register_fx_rate_hint(account, &month.currency_code),
						None,
						None,
					),
				)
				.children(problem)
				.child(
					calm::action(En.register_fx_reset())
						.class("self-start")
						.on_press(move || {
							reset.change(|draft| {
								draft.fx_open = false;
								draft.fx_rate = String::new();
							})
						}),
				)
		} else {
			calm::action(En.register_fx_set())
				.class("self-start")
				.on_press(move || {
					// The amount's keypad would cover the rate on a phone.
					entry.keypad_open.set(false);
					let quoted = quoted.clone().unwrap_or_default();
					entry.change(|draft| {
						draft.fx_open = true;
						draft.fx_rate = quoted;
					})
				})
		};
		Some(
			View()
				.class("gap-1")
				.child(Text(label).class("text-sm").class(crate::theme::TEXT_INK_3))
				.children(self.ledger.writable().then_some(manual)),
		)
	}

	fn keypad(&self) -> Element {
		let decimals = openbudget_money::currency_decimals_for_code(&self.account.currency_code);
		let entry = self.clone();
		let open = self.keypad_open;
		let done = self.clone();
		amount_pad::keypad(
			"register-keypad",
			&self.draft().amount,
			decimals,
			move |key| {
				entry
					.change(|draft| draft.amount = amount_pad::press(&draft.amount, key, decimals));
			},
			Some(Box::new(move || {
				let kind = Kind::money(&done.account.currency_code, Sign::Unsigned);
				let typed = done.draft().amount;
				let amount = number_field::worked_out(&typed, &kind);
				if amount != typed {
					done.change(|draft| draft.amount = amount);
				}
				open.set(false);
			})),
		)
	}

	fn splits(&self) -> Element {
		let draft = self.draft();
		let add = self.clone();
		let toggle = self.clone();
		let currency = &self.account.currency_code;
		let remainder = amount(&draft.amount, currency)
			.unwrap_or_default()
			.saturating_sub(split_sum(&draft.splits, currency).unwrap_or_else(|| {
				draft
					.splits
					.iter()
					.filter_map(|line| amount(&line.amount, currency))
					.fold(0i64, i64::saturating_add)
			}));
		let mut body = View().class("gap-1");
		if draft.splits.is_empty() {
			return body.child(calm::action("Split").on_press(move || {
				toggle.change(|draft| {
					draft.splits = vec![
						Split {
							category: draft.category.clone(),
							amount: String::new(),
						},
						Split::default(),
					];
				});
			}));
		}
		for (index, split) in draft.splits.iter().enumerate() {
			let edit = self.clone();
			let remove = self.clone();
			let label = format!("Line {} amount", index + 1);
			let amount = NumberField::of(
				&("entry-split", index),
				Kind::money(currency, Sign::Unsigned),
				&split.amount,
				move |text| {
					edit.change(|draft| {
						if let Some(line) = draft.splits.get_mut(index) {
							line.amount = text;
						}
					})
				},
			);
			body = body.child(
				View()
					.class("flex-row items-center gap-2")
					.child(self.category_field(Some(index)).class("flex-1"))
					.child(
						View().class("w-28 shrink-0").child(amount.cell(
							&label,
							&split.amount,
							"Amount",
							None,
							|input| input,
						)),
					)
					.child(
						ledger_layout::icon_button(
							&format!("Remove line {}", index + 1),
							Icon::Close,
						)
						.on_press(move || {
							remove.change(|draft| {
								if index < draft.splits.len() {
									draft.splits.remove(index);
								}
							})
						}),
					),
			)
			.children(amount.open_pad(&label, &split.amount, None));
		}
		body.child(
			Text(format!(
				"{} left to split",
				budget_amount(remainder, currency)
			))
			.class(FIGURES),
		)
		.child(
			calm::action("Add a line")
				.on_press(move || add.change(|draft| draft.splits.push(Split::default()))),
		)
		.child(
			calm::action("Use one category")
				.on_press(move || toggle.change(|draft| draft.splits.clear())),
		)
	}

	fn phone_fields(&self) -> Element {
		let draft = self.draft();
		let advanced = self.advanced;
		let picker = self.picker;
		let keypad = self.keypad_open;
		let editing = self.editing_payee;
		let payee_focus = self.payee_focus;
		let payee = if draft.payee.is_empty() {
			"Choose or type"
		} else {
			draft.payee.as_str()
		};
		let category = self
			.categories()
			.into_iter()
			.find(|(id, ..)| draft.category.as_deref() == Some(id));
		let category_name = category.map_or("Choose category", |(_, name, ..)| name);
		let category_marker = category.map(|(_, _, available, code)| {
			calm::money_marker(
				MoneyState::of(available),
				&budget_amount(available, code),
				"text-[0.8125rem]",
				"size-4",
				33,
			)
		});
		let category_value = View()
			.class("min-w-0 flex-row flex-wrap items-center justify-end gap-2")
			.child(Text(category_name.to_owned()).class("min-w-0 text-sm"))
			.children(category_marker);
		let chosen = phone_picker("Category", category_name, category_value)
			.focus_on(self.category_focus)
			.on_press(move || {
				keypad.set(false);
				picker.set(Some(Picker::Category(None)));
			});
		let account = format!("{} · {}", self.account.name, self.account.currency_code);
		View()
			.class("gap-1")
			// The payee row becomes its field while the payee is typed, so the
			// field keeps the row's place near the top of the sheet.
			.child(if editing.get() {
				self.payee_field(false).focus_on(payee_focus)
			} else {
				phone_picker("Payee", payee, Text(payee.to_owned()).class("text-sm"))
					.focus_on(payee_focus)
					.aria_expanded(false)
					.on_press(move || {
						keypad.set(false);
						editing.set(true);
						payee_focus.request();
					})
			})
			.child(self.payee_choices())
			.children((!draft.inflow && self.account.on_budget).then_some(chosen))
			.child(
				phone_picker("Account", &account, Text(account.clone()).class("text-sm"))
					.focus_on(self.account_focus)
					.on_press(move || {
						keypad.set(false);
						picker.set(Some(Picker::Account));
					}),
			)
			.child(self.date_button(self.calendar))
			.children((self.restored && draft != Draft::default()).then(|| {
				let reset = self.clone();
				View()
					.class("flex-row flex-wrap items-center gap-2")
					.child(Text("Draft kept for you.").class("text-sm"))
					.child(
						calm::action("Discard it")
							.on_press(move || reset.change(|draft| *draft = Draft::default())),
					)
			}))
			.children(self.warning(false))
			.children(self.rule_note())
			.children(self.duplicates())
			.children(self.conversion())
			.child(
				calm_forms::disclosure("Memo, split or more", advanced.get()).on_press(move || {
					keypad.set(false);
					advanced.update(|open| *open = !*open);
				}),
			)
			.children(advanced.get().then(|| {
				View()
					.class("gap-2")
					.child(labeled("Memo", self.memo_field()))
					.children((!draft.inflow && self.account.on_budget).then(|| self.splits()))
			}))
	}

	fn save_reason(&self, validation: Option<String>) -> Option<String> {
		self.ledger
			.creates()
			.blocked()
			.map(String::from)
			.or(validation)
			.or_else(|| {
				self.ledger
					.busy()
					.then(|| "Resolve the pending transaction first.".into())
			})
	}

	fn phone_footer(&self) -> Element {
		let validation = self.build(&self.draft());
		let label = validation.as_ref().map_or_else(
			|_| "Save".into(),
			|input| {
				format!(
					"Save {}",
					budget_amount(
						input.amount_minor.saturating_abs(),
						&self.account.currency_code
					)
				)
			},
		);
		let reason = self.save_reason(validation.err());
		let save = self.clone();
		let another = self.clone();
		let keypad = self.keypad_open;

		View()
			.test_id("register-add-footer")
			.class("gap-1")
			.child(
				View()
					.class("flex-row items-center justify-end gap-2")
					.children(
						shown(&reason, &self.draft())
							.map(|reason| calm::disabled_reason(reason).class("min-w-0 flex-1")),
					)
					.child(
						calm::action("Save and add another")
							.unavailable(reason.clone())
							.on_press(move || {
								another.save(true);
								keypad.set(true);
							}),
					),
			)
			.child(
				SketchPrimary(label)
					.unavailable(reason.clone())
					.on_press(move || save.save(false)),
			)
			// One keypad at a time: a split line's or the rate's takes the place
			// of the amount's.
			.children(
				(keypad.get() && !number_field::keypad_is_open()).then(|| self.keypad()),
			)
	}

	fn inline(&self) -> Element {
		let close = self.ledger.ctx.clone();
		let draft = self.draft();
		let reason = self.save_reason(self.build(&draft).err());
		let save = self.clone();
		let another = self.clone();
		let advanced = self.advanced;
		let payee_open = self.payee_open;
		let hide_payee = move |_: &leptoskit::native::NativeEvent| {
			if payee_open.get_untracked() {
				payee_open.set(false);
			}
			EventOutcome::Unhandled
		};
		let save_name = amount(&draft.amount, &self.account.currency_code).map_or_else(
			|| "Save".into(),
			|amount| {
				format!(
					"Save {}",
					budget_amount(amount, &self.account.currency_code)
				)
			},
		);
		let row = View()
			.role(leptoskit::native::Role::Row)
			.test_id("register-entry-cells")
			.class(table::ROW)
			.class("min-h-11")
			.child(View().class(table::CHECK))
			.child(self.inline_date().on(NativeEventSlot::Focus, hide_payee))
			.child(self.inline_payee())
			.child(self.inline_category())
			.child(
				self.amount_field(false, "Spent")
					.class(table::MONEY)
					.on(NativeEventSlot::Focus, hide_payee)
					.on_key(self.inline_field_keys(Some(false))),
			)
			.child(
				self.amount_field(true, "Received")
					.class(table::MONEY)
					.on(NativeEventSlot::Focus, hide_payee)
					.on_key(self.inline_field_keys(Some(true))),
			)
			// Balance and Cleared stay empty while the row is written, so every
			// field sits under its own heading.
			.child(View().class(table::BALANCE))
			.child(View().class(table::CLEARED));
		// The memo under Payee and the actions at the right, on a second line.
		let second = View()
			.class(table::ROW)
			.class("min-h-11 pb-1")
			.child(View().class(table::CHECK))
			.child(View().class(table::DATE).class("max-[899px]:hidden"))
			.child(
				self.memo_field()
					.class("min-w-0 flex-1 max-w-[32rem]")
					.on(NativeEventSlot::Focus, hide_payee)
					.on_key(self.inline_field_keys(None)),
			)
			.child(View().class("min-w-0 flex-1"))
			.child(
				View()
					.class(table::ENTRY_ACTIONS)
					.class("flex-row items-center justify-end gap-1")
					.child(
						SketchPrimary("Save")
							.aria_label(save_name)
							.class("w-[5rem]! min-h-9! px-2! py-1!")
							.unavailable(reason.clone())
							.on_press(move || save.save(false)),
					)
					.child(
						Pressable("Save and add another")
							.class("min-h-8 min-w-7 shrink-0 items-center justify-center")
							.unavailable(reason.clone())
							.child(Icon::Add.draw("size-4", INK_2))
							.on_press(move || another.save(true)),
					)
					.child(
						ledger_layout::icon_button("Memo, split or more", Icon::More)
							.class("size-7!")
							.aria_expanded(advanced.get())
							.on_press(move || advanced.update(|open| *open = !*open)),
					)
					.child(
						ledger_layout::icon_button("Close add transaction", Icon::Close)
							.class("size-7!")
							.on_press(move || close.close_sheet()),
					),
			);
		let entry = self.clone();
		View()
			.test_id("register-add-row")
			.class(crate::theme::BG_SELECT)
			.class("shrink-0")
			.child(row)
			.child(second)
			.children((self.restored && draft != Draft::default()).then(|| {
				let reset = self.clone();
				View()
					.class("flex-row items-center gap-2 px-4")
					.child(Text("Draft kept for you.").class("text-sm"))
					.child(
						calm::action("Discard it")
							.on_press(move || reset.change(|draft| *draft = Draft::default())),
					)
			}))
			// What there is to say comes and goes as an amount is typed. It
			// keeps to a place of its own, or the split lines below would move
			// up and down the page's order, and the browser would rebuild the
			// field being typed in.
			.child(
				View()
					.children(shown(&reason, &draft).map(|reason| calm::disabled_reason(reason).class("px-4 pb-2")))
					.children(self.warning(true).map(|warning| warning.class("px-4 pb-2")))
					.children(self.rule_note().map(|note| note.class("px-4 pb-2")))
					.children(self.duplicates().map(|note| note.class("px-4 pb-2"))),
			)
			.children(
				self.conversion()
					.map(|conversion| conversion.class("px-4 pb-2")),
			)
			.children(advanced.get().then(|| {
				let account = self.picker;
				View()
					.class("gap-2 px-4 pb-2")
					.child(
						calm_forms::picker_row("Account", &self.account.name)
							.focus_on(self.account_focus)
							.on_press(move || account.set(Some(Picker::Account))),
					)
					.children((!draft.inflow && self.account.on_budget).then(|| self.splits()))
			}))
			.on_key(move |key| {
				if key.key == "Enter"
					&& (key.shift || key.meta || key.ctrl || super::selection::text_focused())
				{
					entry.save(!key.shift && !key.meta && !key.ctrl);
					return EventOutcome::Handled;
				}
				if key.key == "Escape" {
					entry.ledger.ctx.close_sheet();
					return EventOutcome::Handled;
				}
				EventOutcome::Unhandled
			})
	}

	/// The keys a field in the inline row answers besides typing. `side` is
	/// whether a money field is the one for money coming in.
	fn inline_field_keys(
		&self,
		side: Option<bool>,
	) -> impl Fn(&KeyPress) -> EventOutcome + Send + Sync + 'static {
		let entry = self.clone();
		move |key| {
			// A sign in an empty field says which way the money went, and takes
			// along the amount on the other side. After a figure in this one it
			// carries on a sum.
			if let Some(side) = side
				&& let Some(inflow) = sign(key)
				&& (entry.draft().inflow != side || entry.draft().amount.is_empty())
			{
				entry.change(|draft| draft.inflow = inflow);
				entry.money_focus[usize::from(inflow)].request();
				return EventOutcome::Handled;
			}
			if key.key != "Enter" {
				return EventOutcome::Unhandled;
			}
			if side.is_some()
				&& !key.shift
				&& !key.meta
				&& !key.ctrl
				&& entry.draft().payee.trim().is_empty()
			{
				entry.payee_focus.request();
				return EventOutcome::Handled;
			}
			entry.save(!key.shift && !key.meta && !key.ctrl);
			EventOutcome::Handled
		}
	}

	fn phone(&self) -> Element {
		let close = self.ledger.ctx.clone();
		let close_button = close.clone();
		let draft = self.draft();
		let out = self.clone();
		let income = self.clone();
		let save = self.clone();
		let editing = self.editing_payee;
		let keypad = self.keypad_open;
		let amount_key = self.clone();
		let currency = &self.account.currency_code;
		let digits = if draft.amount.is_empty() {
			budget_amount(0, currency)
		} else {
			let prefix = openbudget_money::currency_for_code(currency)
				.map(|code| code.symbol)
				.unwrap_or(currency);
			amount_pad::written(prefix, &draft.amount)
		};
		let kind = Kind::money(currency, Sign::Unsigned);
		let decimals = openbudget_money::currency_decimals_for_code(currency);
		let from_file = {
			let opener = FocusRequest::new();
			let ctx = self.ledger.ctx.clone();
			ledger_layout::quiet_action("Add from a file or photo", Icon::Import)
				.test_id("register-add-file")
				.class("self-start")
				.focus_on(opener)
				.on_press(move || {
					crate::components::intake::add_from_file(&ctx.session, &ctx.navigation, opener);
				})
		};
		let watch_wallet = {
			let opener = FocusRequest::new();
			let ctx = self.ledger.ctx.clone();
			ledger_layout::quiet_action("Watch a wallet", Icon::Wallet)
				.test_id("register-add-wallet")
				.class("self-start")
				.focus_on(opener)
				.on_press(move || {
					crate::components::intake::watch_wallet(
						&ctx.session,
						&ctx.navigation,
						Some(opener),
					);
				})
		};
		let header = View()
			.class("flex-row items-center justify-between")
			.child(calm::sheet_title("Add transaction"))
			.child(
				ledger_layout::icon_button("Close add transaction", Icon::Close)
					.on_press(move || close_button.close_sheet()),
			);
		let panel = View()
			.class("gap-2 pb-6")
			.children(
				crate::services::live::observe(
					&self.ledger.ctx.route.entity_id,
					&"entry",
					crate::services::live::Area::Register,
					true,
				)
				.notice(),
			)
			.child(
				Pressable(format!("Amount {digits}"))
					.id("register-amount-display")
					.class("min-h-11 items-center justify-center")
					.aria_expanded(keypad.get())
					.test_id("register-draft-amount")
					// The amount is the hero: large, centred, and in the colour
					// of money going out or coming in once there is one.
					.child(
						Text(digits.clone())
							.class(DISPLAY)
							.class(FIGURES)
							// A long sum shrinks before it wraps.
							.class(if digits.chars().count() <= 14 { "text-4xl" } else { "text-xl" })
							.class(if draft.amount.is_empty() {
								leptoskit_skribble::ink::tone_class("text", INK_3)
							} else if draft.inflow {
								leptoskit_skribble::ink::tone_class("text", crate::theme::MINT.pen)
							} else {
								leptoskit_skribble::ink::tone_class("text", crate::theme::CORAL.pen)
							}),
					)
					.on_key(move |key| {
						let typed = amount_key.draft().amount;
						if typed.is_empty()
							&& let Some(inflow) = sign(key)
						{
							amount_key.change(|draft| draft.inflow = inflow);
							return EventOutcome::Handled;
						}
						if key.meta || key.ctrl || key.alt {
							return EventOutcome::Unhandled;
						}
						match amount_pad::typed(&key.key, true) {
							Some(pressed) => {
								amount_key.change(|draft| {
									draft.amount = amount_pad::press(&typed, pressed, decimals);
								});
								EventOutcome::Handled
							}
							None => EventOutcome::Unhandled,
						}
					})
					.on_press(move || {
						editing.set(false);
						let shown = keypad.get_untracked() && !number_field::keypad_is_open();
						number_field::close_keypad();
						keypad.set(!shown);
					}),
			)
			.children(number_field::comes_to(&draft.amount, &kind).map(|result| {
				View().class("items-center").child(number_field::result(result))
			}))
			// While the payee is typed, the type folds away so the field sits
			// in the top third, clear of the system keyboard.
			.children((!editing.get()).then(|| {
				calm_forms::choice_group(
					"Type",
					[
						calm_forms::choice("Spent", !draft.inflow)
							.on_press(move || out.change(|draft| draft.inflow = false)),
						calm_forms::choice("Received", draft.inflow)
							.on_press(move || income.change(|draft| draft.inflow = true)),
					],
				)
			}))
			.child(self.phone_fields())
			// Beside adding by hand, the file door (a receipt photo or a bank
			// CSV) and a wallet address to watch.
			.child(
				View()
					.class("flex-row flex-wrap gap-x-4")
					.child(from_file)
					.child(watch_wallet),
			);
		let picker = self.picker;
		let close_pane = close.clone();
		ledger_layout::sheet(
			"Add transaction",
			"register-add-sheet",
			ledger_layout::Form::Full,
			ledger_layout::Parts::new(ledger_layout::pane(panel))
				.header(header)
				.footer(self.phone_footer()),
			move || {
				if picker.get_untracked().is_some() {
					picker.set(None);
				} else {
					close_pane.close_sheet();
				}
			},
		)
		.initial_focus("register-amount-display")
		.on_key(move |key| {
			if key.key == "Enter" && (key.meta || key.ctrl) {
				save.save(false);
				EventOutcome::Handled
			} else {
				EventOutcome::Unhandled
			}
		})
	}
}

// These sit inside the sheet's vertical scroller. Give each payee a full
// touch target and move the next one to a new row when space runs out.
fn recent_payees(choices: Vec<Element>) -> Element {
	View()
		.test_id("register-phone-recents")
		.class("min-w-0 flex-row flex-wrap items-center gap-x-2")
		.children(choices)
}

fn phone_picker(label: &str, value: &str, content: Element) -> Element {
	Pressable(format!("{label}: {value}"))
		.class("relative min-h-11 flex-row items-center justify-between gap-2")
		.child(calm::row_rule(calm::Rule::Light))
		.child(Text(label.to_owned()).class("shrink-0 text-sm"))
		.child(View().class("min-w-0 flex-1 items-end").child(content))
		.child(Icon::Right.draw("size-4 shrink-0", INK_3))
}

fn sign(key: &KeyPress) -> Option<bool> {
	if key.meta || key.ctrl || key.alt {
		return None;
	}
	match key.key.as_str() {
		"+" => Some(true),
		"-" | "−" => Some(false),
		_ => None,
	}
}

fn amount_caret(_: &leptoskit::native::NativeEvent) -> EventOutcome {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	{
		use wasm_bindgen::JsCast;
		if let Some(input) = web_sys::window()
			.and_then(|window| window.document())
			.and_then(|document| document.active_element())
			.and_then(|control| control.dyn_into::<web_sys::HtmlInputElement>().ok())
		{
			let end = input.value().encode_utf16().count() as u32;
			let _ = input.set_selection_range(end, end);
		}
	}
	EventOutcome::Unhandled
}

fn dropdown(label: &str, content: Element, height_rem: f32) -> Element {
	View()
		.aria_label(label.to_owned())
		.test_id("register-inline-options")
		.class("absolute left-0 top-full w-[17rem] rounded-md border")
		.class(format!("h-[{height_rem}rem]"))
		.class(crate::theme::BG_PAPER)
		.class(crate::theme::BORDER_CONTROL)
		.child(
			ScrollView()
				.class("min-h-0 flex-1")
				.test_id("register-picker")
				.child(content),
		)
}

fn move_choice(
	key: &KeyPress,
	count: usize,
	open: RwSignal<bool>,
	cursor: RwSignal<usize>,
) -> bool {
	if count == 0 || !matches!(key.key.as_str(), "ArrowDown" | "ArrowUp") {
		return false;
	}
	if open.get_untracked() {
		step_choice(key, count, cursor);
	} else {
		cursor.set(0);
		open.set(true);
	}
	true
}

fn step_choice(key: &KeyPress, count: usize, cursor: RwSignal<usize>) {
	let current = cursor.get_untracked().min(count - 1);
	cursor.set(if key.key == "ArrowUp" {
		(current + count - 1) % count
	} else {
		(current + 1) % count
	});
}

pub(super) fn field(label: &str, value: &str) -> Element {
	TextInput()
		.aria_label(label.to_owned())
		.value(value.to_owned())
		.placeholder(label.to_owned())
		.class("min-w-0 min-h-11 min-[900px]:min-h-8 rounded-md border px-2 text-sm")
		.class(crate::theme::BORDER_CONTROL)
		.class(crate::theme::BG_PAPER)
}

pub(super) fn labeled(label: &str, field: Element) -> Element {
	View()
		.class("min-w-0 gap-1")
		.child(Text(label.to_owned()).class("text-[0.8125rem] font-semibold"))
		.child(field)
}

pub(super) fn form(ledger: &Ledger, wide: bool) -> Element {
	let scope = (ledger.ctx.session.generation(), &ledger.ctx.route.entity_id);
	let draft = ledger.ctx.memory.with(|state| state.draft.clone());
	let account = draft
		.account
		.as_ref()
		.and_then(|id| {
			match ledger.ctx.accounts.state() {
				AccountsState::Ready(accounts) => {
					accounts
						.into_iter()
						.find(|account| account.id.as_ref() == Some(id))
				}
				_ => None,
			}
		})
		.filter(|account| register::is_writable(account, &ledger.ctx.route.entity_id))
		.map(Arc::new)
		.unwrap_or_else(|| Arc::clone(&ledger.account));
	let entity = ledger
		.ctx
		.session
		.budget_entity(&ledger.ctx.route.entity_id);
	let today = crate::services::entity_today(
		entity
			.as_ref()
			.map_or("UTC", |entity| entity.time_zone.as_str()),
	);
	let day = if draft.date.is_empty() {
		today.map(|today| today.to_string()).unwrap_or_default()
	} else {
		draft.date.clone()
	};
	let month_key = table::date(&day).map(|day| day.year() * 100 + day.month() as i32);
	let month = remember_keyed(&(&scope, month_key), || {
		Arc::new(leptoskit::reactive::ArcRwSignal::new(
			None::<Arc<BudgetMonth>>,
		))
	});
	let payees = remember_keyed(&scope, || Arc::new(Vec::<(String, String)>::new()));
	let sides = remember_keyed(&scope, || {
		Arc::new(std::collections::HashMap::<String, (usize, bool)>::new())
	});
	let picker = remember_keyed(&scope, || None::<Picker>);
	let advanced = remember_keyed(&scope, || false);
	let calendar = crate::components::calendar::DatePicker::new(&scope);
	let restored = remember_keyed(&scope, || draft != Draft::default()).get();
	let first_field = calendar.focus();
	let payee_open = remember_keyed(&scope, || false);
	let choice_cursor = remember_keyed(&scope, || 0usize);
	let category_focus = FocusRequest::new();
	let keypad_open = remember_keyed(&scope, || true);
	let editing_payee = remember_keyed(&scope, || false);
	let payee_focus = FocusRequest::new();
	let account_focus = FocusRequest::new();
	let money_focus = [FocusRequest::new(), FocusRequest::new()];
	let split_focus = FocusRequest::new();
	let last_split = remember_keyed(&scope, || None::<usize>);
	let duplicate = remember_keyed(&scope, || None::<((String, String, i64), usize)>);
	remember_keyed(&(&scope, wide), || {
		if wide {
			first_field.request();
		}
		true
	});
	remember_keyed(&(&scope, month_key), || {
		if let Some(key) = month_key {
			let session = ledger.ctx.session.clone();
			let entity = ledger.ctx.route.entity_id.clone();
			let month = month.get_untracked();
			tasks::spawn(async move {
				let snapshot = session
					.request(move |client, token| {
						let entity = entity.clone();
						async move { client.budget_month(&token, &entity, key).await }
					})
					.await;
				if let Ok(snapshot) = snapshot {
					month.set(Some(Arc::new(snapshot)));
				}
			});
		}
		true
	});
	remember_keyed(&scope, || {
		let session = ledger.ctx.session.clone();
		let entity = ledger.ctx.route.entity_id.clone();
		tasks::spawn(async move {
			let list = session
				.request(move |client, token| {
					let entity = entity.clone();
					async move { client.list_payees(&token, &entity).await }
				})
				.await;
			if let Ok(list) = list
				&& payees.try_get_untracked().is_some()
			{
				payees.set(Arc::new(
					list.into_iter()
						.filter_map(|payee| Some((payee.id?, payee.name)))
						.collect(),
				));
			}
		});
		true
	});
	if reads_payee_sides() {
		remember_keyed(&(&scope, "sides"), || {
			let session = ledger.ctx.session.clone();
			let entity = ledger.ctx.route.entity_id.clone();
			tasks::spawn(async move {
				let stats = session
					.request(move |client, token| {
						let entity = entity.clone();
						async move { client.payee_stats(&token, &entity).await }
					})
					.await;
				if let Ok(stats) = stats {
					let _ = sides.try_set(Arc::new(
						stats
							.into_iter()
							.map(|row| {
								let takes = row.in_minor.saturating_abs() > row.out_minor.saturating_abs();
								(row.payee_id, (row.count, takes))
							})
							.collect(),
					));
				}
			});
			true
		});
	}
	let snapshot = month.get().get();
	let quote = load_quote(
		ledger,
		&account.currency_code,
		snapshot.as_ref().map(|month| month.currency_code.as_str()),
		&day,
	);
	let entry = Entry {
		ledger: ledger.clone(),
		intent: ledger.create_intent(),
		account,
		month: snapshot,
		quote,
		payees: payees.get(),
		sides: sides.get(),
		day,
		picker,
		advanced,
		calendar,
		restored,
		first_field,
		payee_open,
		choice_cursor,
		category_focus,
		keypad_open,
		editing_payee,
		payee_focus,
		account_focus,
		money_focus,
		split_focus,
		last_split,
		duplicate,
	};
	if let Some(date) =
		calendar.render_optional("Choose transaction date", table::date(&entry.day), {
			let entry = entry.clone();
			move |day| entry.change(|draft| draft.date = day.to_string())
		}) {
		#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
		crate::navigation::on_system_back(move || calendar.dismiss());
		let cancel = calendar;
		return ledger_layout::sheet(
			"Choose transaction date",
			"register-date-sheet",
			ledger_layout::Form::Fit,
			ledger_layout::pane(date),
			move || {
				cancel.dismiss();
			},
		);
	}
	if let Some(selection) = picker
		.get()
		.filter(|selection| !wide || *selection != Picker::Category(None))
	{
		#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
		{
			let back = entry.clone();
			crate::navigation::on_system_back(move || {
				back.dismiss_picker(selection);
				true
			});
		}
		let content = entry.picker(selection);
		return ledger_layout::sheet(
			"Transaction options",
			"register-picker",
			ledger_layout::Form::Full,
			ledger_layout::pane(content),
			move || entry.dismiss_picker(selection),
		);
	}
	if wide { entry.inline() } else { entry.phone() }
}

/// An exchange rate, to more places than any provider quotes.
fn rate_kind() -> Kind {
	Kind::number(10, Sign::Unsigned, "")
}

fn typed_rate(draft: &Draft) -> String {
	number_field::worked_out(&draft.fx_rate, &rate_kind())
}

/// Whether `text` is a positive decimal rate the money library converts
/// at, such as `0.79`.
fn valid_rate(text: &str) -> bool {
	!text.is_empty()
		&& text
			.chars()
			.all(|char| char.is_ascii_digit() || char == '.')
		&& openbudget_money::convert_minor_units(1_000_000_000, text, 0, 0)
			.is_some_and(|value| value > 0)
}

fn load_quote(
	ledger: &Ledger,
	from: &str,
	to: Option<&str>,
	day: &str,
) -> Option<Arc<FxQuoteView>> {
	let to = to.filter(|to| *to != from)?;
	let date = table::wire_day(table::date(day)?);
	let key = (ledger.ctx.session.generation(), from, to, &date);
	let quote = remember_keyed(&key, || None::<Arc<FxQuoteView>>);
	remember_keyed(&key, || {
		let (from, to, date) = (from.to_owned(), to.to_owned(), date.clone());
		let session = ledger.ctx.session.clone();
		tasks::spawn(async move {
			let result = session
				.request(move |client, token| {
					let (from, to, date) = (from.clone(), to.clone(), date.clone());
					async move { client.fx_quote(&token, &from, &to, &date).await }
				})
				.await;
			if let Ok(result) = result
				&& quote.try_get_untracked().is_some()
			{
				quote.set(Some(Arc::new(result)));
			}
		});
		true
	});
	quote.get()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn recent_payees_fit_inside_the_phone_sheet() {
		use leptoskit::native::Role;
		use leptoskit_testing::{Finder, Queries, WidgetTester};

		let names = [
			"Corner Fresh",
			"Station Road Cafe",
			"Bookshop and stationers near the railway station",
			"Fuel stop",
			"Central Market",
		];
		let mut tester = WidgetTester::new(
			move || {
				let choices = names.map(|name| {
					ledger_layout::chip(name, name.to_owned(), false, None).on_press(|| {})
				});
				View()
					.class("w-full px-4")
					.child(recent_payees(choices.into()))
			},
			320.0,
			568.0,
		)
		.unwrap();
		for width in [320.0, 360.0, 390.0, 430.0] {
			tester.resize(width, 844.0).unwrap();
			let row = tester
				.get_by_test_id("register-phone-recents")
				.unwrap()
				.frame;
			for name in names {
				let choice = tester
					.find(&Finder::aria_role(Role::Button, name))
					.unwrap()
					.frame;
				let text = tester.get_by_text(name).unwrap().frame;
				assert!(choice.height >= 44.0, "{name}: {choice:?}");
				for item in [choice, text] {
					assert!(item.x >= row.x - 0.5, "{name}: {item:?}");
					assert!(
						item.x + item.width <= row.x + row.width + 0.5,
						"{name}: {item:?}"
					);
				}
			}
		}
	}

	#[test]
	fn amount_parser_never_rounds_an_entered_fraction() {
		assert_eq!(amount("12.40", "GBP"), Some(1240));
		assert_eq!(amount("1200", "JPY"), Some(1200));
		assert_eq!(amount("1200.5", "JPY"), None);
		assert_eq!(amount("12.401", "GBP"), None);
		assert_eq!(amount("92233720368547758.08", "GBP"), None);
	}

	#[test]
	fn split_arithmetic_uses_minor_units_and_rejects_partial_lines() {
		let split = |amount: &str| {
			Split {
				amount: amount.into(),
				category: Some("food".into()),
			}
		};
		assert_eq!(split_sum(&[split("10"), split("2.40")], "GBP"), Some(1240));
		assert_eq!(split_sum(&[split("10"), split("")], "GBP"), None);
		assert_eq!(split_sum(&[split("10"), split("2.401")], "GBP"), None);
		assert_eq!(
			split_sum(&[split("92233720368547758.07"), split("0.01")], "GBP"),
			None
		);
		let account: Account = serde_json::from_value(serde_json::json!({
			"id":"bank", "entityId":"budget", "name":"Everyday", "kind":"checking",
			"currencyCode":"JPY", "balanceSource":"transactions", "balanceMinor":0, "onBudget":true
		}))
		.unwrap();
		let draft = Draft {
			amount: "123".into(),
			payee: "Lunch".into(),
			splits: vec![
				split("100"),
				Split {
					category: Some("travel".into()),
					amount: "23".into(),
				},
			],
			..Draft::default()
		};
		let parsed = input(&draft, &account, "2026-01-01", true).unwrap();
		assert_eq!(
			serde_json::to_value(parsed).unwrap(),
			serde_json::json!({
				"accountId":"bank", "date":"2026-01-01T00:00:00.000Z",
				"amountMinor":-123, "description":"Lunch", "payeeName":"Lunch", "status":"uncleared",
				"lines":[{"amountMinor":-100,"envelopeId":"food"},
						 {"amountMinor":-23,"envelopeId":"travel"}]
			})
		);
	}
}
