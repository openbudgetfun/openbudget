//! A linked transfer between open transaction accounts in the user's budgets.

use chrono::Datelike;
use leptoskit::native::EventOutcome;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_money::currency_symbol_for_code;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::FxQuoteView;
use openbudget_serverpod_client::TransactionView;
use openbudget_serverpod_client::TransferInput;
use openbudget_serverpod_client::TransferReceipt;

use super::changes::Change;
use super::changes::Mutation;
use super::entry::amount;
use super::table::Ledger;
use super::table::{self};
use crate::components::balances::account_figure;
use crate::components::balances::budget_amount;
use crate::components::balances::named_amount;
use crate::components::balances::owed_or;
use crate::components::calm;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::responsive_primary;
use crate::services::register;
use crate::services::tasks;
use crate::theme::*;

#[derive(Clone, Default)]
struct Draft {
	from: String,
	to: String,
	sent: String,
	received: Option<String>,
	date: String,
	memo: String,
	envelope: Option<String>,
}

#[derive(Clone)]
struct AccountChoice {
	account: Account,
	budget: String,
}

#[derive(Clone, Default)]
enum Choices {
	#[default]
	Loading,
	Failed,
	Ready(Vec<AccountChoice>),
}

fn load_choices(ledger: &Ledger, state: RwSignal<Choices>) {
	let session = ledger.ctx.session.clone();
	state.set(Choices::Loading);
	tasks::spawn(async move {
		let result = session
			.request(|client, token| {
				async move {
					let budgets = client.list_entities(&token, Some(false)).await?;
					let accounts = client.list_all_accounts(&token).await?;
					Ok(accounts
						.into_iter()
						.filter_map(|account| {
							let budget = budgets.iter().find(|budget| {
								budget.id.as_deref() == Some(&account.entity_id)
									&& budget.archived_at.is_none()
							})?;
							register::is_writable(&account, &account.entity_id).then(|| {
								AccountChoice {
									account,
									budget: budget.name.clone(),
								}
							})
						})
						.collect())
				}
			})
			.await;
		let _ = state.try_set(result.map_or(Choices::Failed, Choices::Ready));
	});
}

fn market_quote(
	ledger: &Ledger,
	from: &str,
	to: &str,
	day: chrono::NaiveDate,
) -> Option<Result<FxQuoteView, ()>> {
	let key = (ledger.ctx.session.generation(), from, to, day);
	let result = remember_keyed(&key, || None);
	remember_keyed(&key, || {
		let session = ledger.ctx.session.clone();
		let (from, to) = (from.to_owned(), to.to_owned());
		tasks::spawn(async move {
			let wire_day = table::wire_day(day);
			let quote = session
				.request(move |client, token| {
					let (from, to, date) = (from.clone(), to.clone(), wire_day.clone());
					async move { client.fx_quote(&token, &from, &to, &date).await }
				})
				.await;
			let _ = result.try_set(Some(quote.map_err(|_| ())));
		});
		true
	});
	result.get()
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Side {
	From,
	To,
}

impl Side {
	fn label(self) -> &'static str {
		match self {
			Self::From => "From",
			Self::To => "To",
		}
	}
}

pub(super) fn original(row: &TransactionView) -> Option<TransferInput> {
	let peer = row.transfer_peer.as_ref()?;
	let own_id = row.transaction.account_id.clone();
	let other_id = peer.account_id.clone()?;
	let own = (
		own_id,
		row.transaction.amount_minor,
		row.account_currency_code.as_str(),
	);
	let other = (other_id, peer.amount_minor?, peer.currency_code.as_deref()?);
	let (from, to) = if own.1 < 0 {
		(own, other)
	} else {
		(other, own)
	};
	let receipt = if from.2 == to.2 {
		TransferReceipt::SameCurrency
	} else {
		TransferReceipt::Explicit(to.1)
	};
	let mut input = TransferInput::new(
		from.0,
		to.0,
		row.transaction.date.clone(),
		from.1.checked_abs()?,
		receipt,
	);
	input.memo.clone_from(&row.transaction.memo);
	input.envelope_id = row.lines.first().and_then(|line| line.envelope_id.clone());
	input.status = row
		.transaction
		.status
		.unwrap_or(openbudget_serverpod_client::TransactionStatus::Uncleared);
	Some(input)
}

fn from_existing(row: &TransactionView) -> Option<Draft> {
	let peer = row.transfer_peer.as_ref()?;
	let format = |value: i64, currency: &str| {
		openbudget_money::format_minor_units(
			value.saturating_abs(),
			openbudget_money::currency_decimals_for_code(currency),
		)
	};
	let own = (
		row.transaction.account_id.clone(),
		format(row.transaction.amount_minor, &row.account_currency_code),
	);
	let other = (
		peer.account_id.clone()?,
		format(peer.amount_minor?, peer.currency_code.as_deref()?),
	);
	let (from, to) = if row.transaction.amount_minor < 0 {
		(own, other)
	} else {
		(other, own)
	};
	Some(Draft {
		from: from.0,
		to: to.0,
		sent: from.1,
		received: Some(to.1),
		date: table::date(&row.transaction.date)?.to_string(),
		memo: row.transaction.memo.clone().unwrap_or_default(),
		envelope: row.lines.first().and_then(|line| line.envelope_id.clone()),
	})
}

fn envelope_picker(
	ledger: &Ledger,
	from: &Account,
	day: chrono::NaiveDate,
	draft: RwSignal<Draft>,
) -> Element {
	let month = day.year() * 100 + day.month() as i32;
	let entity = &from.entity_id;
	let key = (ledger.ctx.session.generation(), entity, month);
	let result = remember_keyed(&key, || None);
	remember_keyed(&key, || {
		let session = ledger.ctx.session.clone();
		let entity = entity.clone();
		tasks::spawn(async move {
			let request = session
				.request(|client, token| {
					let entity = entity.clone();
					async move { client.budget_month(&token, &entity, month).await }
				})
				.await;
			let envelopes = request
				.ok()
				.filter(|plan| plan.entity_id == entity && plan.month == month)
				.map(|plan| {
					plan.envelopes
						.into_iter()
						.filter_map(|row| {
							let envelope = row.envelope;
							if envelope.is_hidden || envelope.entity_id != entity {
								return None;
							}
							Some((envelope.id?, envelope.name))
						})
						.collect::<Vec<_>>()
				});
			let _ = result.try_set(Some(envelopes));
		});
		true
	});
	match result.get() {
		None => calm::status("Loading envelopes…"),
		Some(None) => {
			calm::status(
				"Could not load envelopes. Your transfer draft is kept. You can leave it unassigned.",
			)
		}
		Some(Some(envelopes)) => {
			let selected = draft.get().envelope;
			calm_forms::choice_group(
				"Envelope",
				std::iter::once((None, "Unassigned".into()))
					.chain(envelopes.into_iter().map(|(id, name)| (Some(id), name)))
					.map(|(id, name)| {
						calm_forms::choice(&name, selected == id).on_press(move || {
							draft.update(|draft| draft.envelope.clone_from(&id));
						})
					}),
			)
		}
	}
}

fn picker(
	side: Side,
	accounts: &[AccountChoice],
	pair: (Option<&Account>, Option<&Account>),
	change: Option<i64>,
	entity_id: &str,
	active: RwSignal<Option<Side>>,
	pick: impl Fn(String) + Send + Sync + Clone + 'static,
) -> Element {
	let label = side.label();
	let open = active.get() == Some(side);
	let (chosen, other) = match side {
		Side::From => pair,
		Side::To => (pair.1, pair.0),
	};
	// With nothing chosen and the accounts already listed, the list is the
	// question: a row saying "Choose account" above it would ask twice.
	let head = match (chosen, open) {
		(None, true) => {
			Text(label.to_owned())
				.class("pt-3 text-base font-bold")
				.test_id(format!("register-transfer-{label}-heading"))
		}
		_ => {
			let row = match chosen {
				Some(account) => outcome(side, account, change),
				None => calm_forms::picker_row(label, "Choose account"),
			};
			row.aria_expanded(open).on_press(move || {
				active.set(if open { None } else { Some(side) });
			})
		}
	};
	View()
		.class("gap-1")
		.child(head)
		.children(open.then(|| {
			let choices = accounts.iter().filter_map(|choice| {
				let account = &choice.account;
				let id = account.id.clone()?;
				let selected = chosen.and_then(|account| account.id.as_ref()) == Some(&id);
				let enabled = other.is_none_or(|other| {
					other.id.as_ref() != Some(&id)
						&& (other.entity_id == entity_id || account.entity_id == entity_id)
				});
				if !enabled {
					return None;
				}
				let pick = pick.clone();
				let description = format!(
					"{} · Balance {}",
					choice.budget,
					owed_or(
						&account.kind,
						account.balance_minor,
						&account.currency_code,
						openbudget_money::format_minor_for_code,
					)
				);
				Some(
					calm_forms::choice_detail(&account.name, &description, selected)
						.test_id(format!("register-transfer-{label}-{id}"))
						.on_press(move || {
							pick(id.clone());
							active.set(None);
						}),
				)
			});
			calm_forms::choice_group(label, choices)
		}))
}

pub(super) fn sheet(ledger: &Ledger, existing: Option<&TransactionView>) -> Element {
	let scope = (
		ledger.ctx.session.generation(),
		&ledger.ctx.route.entity_id,
		ledger.ctx.route.txn.as_deref(),
	);
	let choices = remember_keyed(&scope, Choices::default);
	remember_keyed(&scope, || {
		load_choices(ledger, choices);
		true
	});
	let availability = choices.get();
	let accounts = match &availability {
		Choices::Ready(items) => items.as_slice(),
		_ => &[],
	};
	let draft = remember_keyed(&scope, || {
		existing.and_then(from_existing).unwrap_or_else(|| {
			Draft {
				from: ledger.account.id.clone().unwrap_or_default(),
				date: crate::services::initial_date(),
				..Draft::default()
			}
		})
	});
	let value = draft.get();
	let calendar = crate::components::calendar::DatePicker::new(&scope);
	let day = table::date(&value.date);
	if let Some(picker) = calendar.render_optional("Choose transfer date", day, move |chosen| {
		draft.update(|draft| {
			draft.date = chosen.to_string();
			draft.envelope = None;
		});
	}) {
		#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
		crate::navigation::on_system_back(move || calendar.dismiss());
		return ledger_layout::sheet(
			"Choose transfer date",
			"register-transfer-date",
			ledger_layout::Form::Fit,
			ledger_layout::pane(picker),
			move || {
				calendar.dismiss();
			},
		);
	}
	let active = remember_keyed(&scope, || existing.is_none().then_some(Side::To));
	let show_envelopes = remember_keyed(&scope, || false);
	let from = accounts
		.iter()
		.map(|choice| &choice.account)
		.find(|account| account.id.as_deref() == Some(&value.from));
	let to = accounts
		.iter()
		.map(|choice| &choice.account)
		.find(|account| account.id.as_deref() == Some(&value.to));
	let from_code = from.map(|account| account.currency_code.as_str());
	let to_code = to.map(|account| account.currency_code.as_str());
	let foreign = from_code.zip(to_code).is_some_and(|(from, to)| from != to);
	let sent = from_code
		.and_then(|code| amount(&value.sent, code))
		.filter(|minor| *minor > 0);
	let quote_key = from_code
		.zip(to_code)
		.zip(day)
		.filter(|_| foreign && sent.is_some());
	let quote = quote_key.and_then(|((from, to), day)| market_quote(ledger, from, to, day));
	let estimated = quote
		.as_ref()
		.and_then(|quote| quote.as_ref().ok())
		.zip(quote_key)
		.zip(sent)
		.and_then(|((quote, ((from, to), day)), sent)| estimate(quote, from, to, day, sent));
	let received = to_code
		.zip(value.received.as_deref())
		.and_then(|(code, value)| amount(value, code))
		.filter(|minor| *minor > 0);
	let receipt = if foreign {
		if value.received.is_some() {
			received.map(TransferReceipt::Explicit)
		} else {
			(estimated.is_some() || quote.is_some()).then_some(TransferReceipt::MarketRate)
		}
	} else {
		Some(TransferReceipt::SameCurrency)
	};
	let can_pair = from.zip(to).is_some_and(|(from, to)| {
		value.from != value.to
			&& (from.entity_id == ledger.ctx.route.entity_id
				|| to.entity_id == ledger.ctx.route.entity_id)
	});
	let leaves_plan = from.zip(to).is_some_and(|(from, to)| {
		from.on_budget && (!to.on_budget || from.entity_id != to.entity_id)
	});
	let input = if can_pair {
		day.zip(sent).zip(receipt).map(|((day, sent), receipt)| {
			let mut input = TransferInput::new(
				value.from.clone(),
				value.to.clone(),
				table::wire_day(day),
				sent,
				receipt,
			);
			input.memo = (!value.memo.trim().is_empty()).then(|| value.memo.trim().to_owned());
			if let Some(row) = existing {
				input.status = row
					.transaction
					.status
					.unwrap_or(openbudget_serverpod_client::TransactionStatus::Uncleared);
			}
			input.envelope_id = if leaves_plan {
				value.envelope.clone()
			} else {
				None
			};
			input
		})
	} else {
		None
	};
	let title = if existing.is_some() {
		"Edit transfer"
	} else {
		"Transfer"
	};
	let close = ledger.ctx.clone();
	let close_button = close.clone();
	let mut confirmation = None;
	let mut body = View().class("gap-2 min-[360px]:gap-5 min-[900px]:gap-2").child(
		View()
			.class("flex-row items-center justify-between")
			.child(calm::sheet_title(title))
			.child(
				ledger_layout::icon_button("Close transfer", Icon::Close)
					.on_press(move || close_button.close_sheet()),
			),
	);
	if matches!(availability, Choices::Loading) {
		body = body.child(super::pencil("Loading transfer accounts", 3));
	} else if matches!(availability, Choices::Failed) {
		let ledger = ledger.clone();
		body = body.child(calm::error_retry(
			"Could not load transfer accounts. Your transfer draft is kept.",
			move || load_choices(&ledger, choices),
		));
	} else if accounts.len() < 2 {
		body = body.child(
			Text("You need two open transaction accounts to transfer money.").class("text-sm"),
		);
	} else {
		let update_amount = ledger.clone();
		let existing_id = existing.and_then(|row| row.transfer_peer.as_ref()?.transfer_id.clone());
		let inverse = existing
			.and_then(original)
			.zip(existing_id.clone())
			.map(|(input, id)| {
				Mutation::Transfer {
					id: Some(id),
					input,
				}
			});
		// A new transfer names what is left in the account it came from.
		let result_message = sent.zip(from).zip(to).map(|((sent, from), to)| {
			let code = &from.currency_code;
			let left = if existing.is_none() {
				format!(
					" {} has {}.",
					from.name,
					account_figure(&from.kind, from.balance_minor.saturating_sub(sent), code)
				)
			} else {
				String::new()
			};
			format!(
				"Transferred {} to {}.{left}",
				budget_amount(sent, code),
				to.name
			)
		});
		let save = std::sync::Arc::new(move || {
			let (Some(input), Some(message)) = (input.clone(), result_message.clone()) else {
				return;
			};
			if update_amount.busy() {
				return;
			}
			update_amount.commit(Change {
				mutation: Mutation::Transfer {
					id: existing_id.clone(),
					input,
				},
				inverse: inverse.clone(),
				preview: None,
				message,
				submitted: None,
				cover: None,
			});
			update_amount.ctx.close_sheet();
		});
		let sent_label = from_code.map_or_else(
			|| "Amount sent".into(),
			|code| format!("Amount sent · {code}"),
		);
		let received_label = to_code.map_or_else(
			|| "Amount received".into(),
			|code| format!("Amount received · {code}"),
		);
		let reason = if !can_pair {
			Some("Choose two different accounts, including one from this budget.".into())
		} else if sent.is_none() {
			Some("Type the amount that left the account.".into())
		} else if day.is_none() {
			Some("Enter a date in YYYY-MM-DD format.".into())
		} else if foreign && value.received.is_some() && received.is_none() {
			Some("Type the amount that arrived in the other account.".into())
		} else if foreign && value.received.is_none() && quote.is_none() {
			Some("Looking up the market rate. You can enter the amount received.".into())
		} else {
			ledger
				.busy()
				.then(|| "Resolve the pending transaction first.".into())
		};
		let rate = if foreign && value.received.is_some() {
			sent.zip(received)
				.zip(from_code.zip(to_code))
				.map(|((sent, received), (from, to))| {
					Text(format!(
						"Implied rate · 1 {from} = {} {to}",
						implied_rate(sent, from, received, to)
					))
					.class("text-sm")
					.class(tone_class("text", INK_3))
				})
		} else if let Some(((minor, rate_day), quote)) =
			estimated.zip(quote.as_ref().and_then(|quote| quote.as_ref().ok()))
		{
			Some(
				View()
					.class("gap-1")
					.role(leptoskit::native::Role::Status)
					.child(Text(format!(
						"About {}",
						openbudget_money::format_minor_for_code(minor, &quote.to_currency_code)
					)))
					.child(Text(format!(
						"1 {} = {} {}",
						quote.from_currency_code, quote.rate, quote.to_currency_code
					)))
					.child(Text(format!(
						"Market rate: {}",
						rate_day.format("%-d %b %Y")
					)))
					.children(quote.is_stale.then(|| Text("Stale")))
					.class("text-sm"),
			)
		} else if foreign && quote.is_some() {
			Some(
				Text(
					"No market rate is available for this transfer date. You can enter the amount received.",
				)
				.class("text-sm"),
			)
		} else {
			None
		};
		let received_text = value
			.received
			.clone()
			.or_else(|| {
				let (minor, _) = estimated?;
				Some(openbudget_money::format_minor_units(
					minor,
					openbudget_money::currency_decimals_for_code(to_code?),
				))
			})
			.unwrap_or_default();
		// An edit already counts in both balances. Project a new transfer
		// only once both endpoints are known.
		let (outgoing, incoming) = if existing.is_none() && can_pair {
			let arrives = if foreign {
				received.or(estimated.map(|(minor, _)| minor))
			} else {
				sent
			};
			(sent.map(|sent| -sent), arrives)
		} else {
			(None, None)
		};
		body = body
			.child(picker(
				Side::From,
				accounts,
				(from, to),
				outgoing,
				&ledger.ctx.route.entity_id,
				active,
				move |id| {
					draft.update(|draft| {
						draft.from = id;
						draft.sent.clear();
						draft.received = None;
						draft.envelope = None;
					})
				},
			))
			.child(picker(
				Side::To,
				accounts,
				(from, to),
				incoming,
				&ledger.ctx.route.entity_id,
				active,
				move |id| {
					draft.update(|draft| {
						draft.to = id;
						draft.received = None;
						draft.envelope = None;
					})
				},
			))
			.child(sketch_field(
				&sent_label,
				41,
				TextInput()
					.value(value.sent.clone())
					.placeholder(format!(
						"{}0.00",
						from_code.map(currency_symbol_for_code).unwrap_or_default()
					))
					.class(FIGURES)
					.class("text-2xl")
					.keyboard(calm_forms::amount_keyboard(from_code.unwrap_or_default()))
					.on_change(move |text| draft.update(|draft| draft.sent = text.to_owned())),
			))
			.children(foreign.then(|| {
				sketch_field(
					&received_label,
					43,
					TextInput()
						.value(received_text.clone())
						.placeholder(received_label.clone())
						.keyboard(calm_forms::amount_keyboard(to_code.unwrap_or_default()))
						.on_change(move |text| {
							draft.update(|draft| {
								draft.received = (!text.is_empty()).then(|| text.to_owned())
							})
						}),
				)
			}))
			.children(rate)
			.child(calm_forms::required_date_picker(calendar, "Date", day))
			.children(leaves_plan.then(|| {
				calm_forms::disclosure("Choose an envelope (optional)", show_envelopes.get())
					.on_press(move || show_envelopes.set(!show_envelopes.get()))
			}))
			.children(
				from.zip(day)
					.filter(|_| leaves_plan && show_envelopes.get())
					.map(|(from, day)| envelope_picker(ledger, from, day, draft)),
			)
			.child(sketch_field(
				"Memo",
				47,
				TextInput()
					.value(value.memo.clone())
					.placeholder("What's it for? (optional)")
					.on_change(move |text| draft.update(|draft| draft.memo = text.to_owned())),
			));
		let button = if existing.is_some() {
			SketchPrimary("Save transfer")
		} else if let Some((amount, code)) = sent.zip(from_code) {
			transfer_button(&budget_amount(amount, code), to)
		} else {
			SketchPrimary("Transfer money")
		}
		.on_press({
			let save = save.clone();
			move || save()
		});
		confirmation = Some((calm::primary_with_reason(button, reason), save));
	}
	let parts = ledger_layout::Parts::titled(body);
	let (parts, save) = match confirmation {
		Some((footer, save)) => (parts.footer(footer), Some(save)),
		None => (parts, None),
	};
	ledger_layout::sheet(
		title,
		"register-transfer-sheet",
		ledger_layout::Form::Full,
		parts,
		move || close.close_sheet(),
	)
	.on_key(move |key| {
		if key.key == "Enter"
			&& (key.meta || key.ctrl)
			&& let Some(save) = &save
		{
			save();
			EventOutcome::Handled
		} else {
			EventOutcome::Unhandled
		}
	})
}

/// Keep one focusable button with the full move as its accessible name.
/// Below 360 points a long destination can take two extra lines in the
/// pinned footer. It is already spelled out in the To picker.
fn transfer_button(amount: &str, to: Option<&Account>) -> Element {
	let short = format!("Transfer {amount}");
	let Some(to) = to else {
		return SketchPrimary(short);
	};
	let full = format!("{short} to {}", to.name);
	if to.name.chars().count() > 24 {
		responsive_primary(full, short)
	} else {
		SketchPrimary(full)
	}
}

/// The picker is also the balance preview. The name can wrap without
/// competing with the figure for the width of the sheet.
fn outcome(side: Side, account: &Account, change: Option<i64>) -> Element {
	let (pen, seed) = match side {
		Side::From => (OVERSPENT_PEN, 141),
		Side::To => (FUNDED_PEN, 143),
	};
	let label = side.label();
	let figure = |minor| owed_or(&account.kind, minor, &account.currency_code, named_amount);
	let now = figure(account.balance_minor);
	let projected = change.and_then(|delta| account.balance_minor.checked_add(delta));
	let after = projected.map(figure);
	let overdrawn = side == Side::From
		&& matches!(account.kind.as_str(), "checking" | "savings" | "cash")
		&& projected.is_some_and(|balance| balance < 0);
	let (when, ink) = if overdrawn {
		("After · overdrawn", pen)
	} else if after.is_some() {
		("After", pen)
	} else {
		("Now", INK)
	};
	let title = format!("{label}: {} · {}", account.name, account.currency_code);
	Pressable(title)
		.class("min-w-0 w-full")
		.aria_description(match &after {
			Some(after) if overdrawn => format!("{now} becomes {after}, overdrawn"),
			Some(after) => format!("{now} becomes {after}"),
			None => format!("Balance {now}"),
		})
		.child(crate::components::sketch::sticker(
			crate::theme::hue_for(&account.name),
			seed,
			View()
				.class("min-w-0 gap-1 px-3 py-2")
				.child(
					View()
						.class("flex-row items-center gap-2")
						.child(
							Text(format!("{label} · {}", account.name))
								.class("min-w-0 flex-1 text-base font-semibold"),
						)
						.child(calm::chevron()),
				)
				.children(after.is_some().then(|| {
					View()
						.class("hidden min-[360px]:flex text-sm")
						.class("flex-row flex-wrap items-center justify-between gap-x-2")
						.class(tone_class("text", INK_2))
						.child(Text("Now"))
						.child(Text(now.clone()).class("min-w-0 tabular-nums"))
				}))
				.child(
					View()
						.role(leptoskit::native::Role::Status)
						.test_id(format!("register-transfer-outcome-{label}"))
						.class("flex-row flex-wrap items-center justify-between gap-x-2")
						.child(Text(when).class("text-sm").class(tone_class("text", INK_2)))
						.child(
							Text(after.unwrap_or(now))
								.class(FIGURES)
								.class("min-w-0 text-lg")
								.class(tone_class("text", ink)),
						),
				),
		))
}

fn estimate(
	quote: &FxQuoteView,
	from: &str,
	to: &str,
	day: chrono::NaiveDate,
	sent: i64,
) -> Option<(i64, chrono::NaiveDate)> {
	let rate_day = chrono::DateTime::parse_from_rfc3339(&quote.rate_date)
		.ok()?
		.to_utc()
		.date_naive();
	if quote.from_currency_code != from
		|| quote.to_currency_code != to
		|| quote.source != "market"
		|| rate_day > day
	{
		return None;
	}
	let amount = openbudget_money::convert_minor_units(
		sent,
		&quote.rate,
		openbudget_money::currency_decimals_for_code(from),
		openbudget_money::currency_decimals_for_code(to),
	)?;
	(amount > 0).then_some((amount, rate_day))
}

fn implied_rate(sent: i64, from: &str, received: i64, to: &str) -> String {
	let numerator = u128::from(received.unsigned_abs())
		* 10u128.pow(openbudget_money::currency_decimals_for_code(from) as u32 + 6);
	let denominator = u128::from(sent.unsigned_abs())
		* 10u128.pow(openbudget_money::currency_decimals_for_code(to) as u32);
	let scaled = (numerator + denominator / 2) / denominator;
	let formatted = format!("{}.{:06}", scaled / 1_000_000, scaled % 1_000_000);
	formatted
		.trim_end_matches('0')
		.trim_end_matches('.')
		.to_owned()
}

/// A field drawn like every other form's: the label above and the
/// hand-drawn box around the input, the same as Add account.
fn sketch_field(label: &str, seed: i64, input: Element) -> Element {
	crate::components::sketch::labeled_editor(label, input, seed)
}
