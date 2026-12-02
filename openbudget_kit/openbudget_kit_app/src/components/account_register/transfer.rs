//! One linked transfer, with the amount on each side entered in its own currency.

use leptoskit::native::EventOutcome;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::TransactionView;
use openbudget_serverpod_client::TransferInput;
use openbudget_serverpod_client::TransferReceipt;

use super::changes::Change;
use super::changes::Mutation;
use super::entry::amount;
use super::entry::field;
use super::entry::labeled;
use super::table::Ledger;
use super::table::{self};
use crate::components::balances::budget_amount;
use crate::components::calm;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::services::budget_accounts::AccountsState;
use crate::services::register;
use crate::theme::*;

#[derive(Clone, Default)]
struct Draft {
	from: String,
	to: String,
	sent: String,
	received: String,
	date: String,
	memo: String,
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
		received: to.1,
		date: table::date(&row.transaction.date)?.to_string(),
		memo: row.transaction.memo.clone().unwrap_or_default(),
	})
}

fn picker(
	side: Side,
	accounts: &[Account],
	chosen: &str,
	exclude: &str,
	active: RwSignal<Option<Side>>,
	pick: impl Fn(String) + Send + Sync + Clone + 'static,
) -> Element {
	let label = side.label();
	let open = active.get() == Some(side);
	let value = accounts
		.iter()
		.find(|account| account.id.as_deref() == Some(chosen))
		.map(|account| format!("{} · {}", account.name, account.currency_code))
		.unwrap_or_else(|| "Choose account".into());
	View()
		.class("gap-1")
		.child(
			calm_forms::picker_row(label, &value)
				.aria_expanded(open)
				.on_press(move || {
					active.set(if open { None } else { Some(side) });
				}),
		)
		.children(open.then(|| {
			let choices = accounts.iter().filter_map(|account| {
				let id = account.id.clone().filter(|id| id != exclude)?;
				let selected = chosen == id;
				let pick = pick.clone();
				Some(
					calm_forms::choice_detail(&account.name, &account.currency_code, selected)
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
	let accounts = match ledger.ctx.accounts.state() {
		AccountsState::Ready(items) => items,
		_ => Vec::new(),
	};
	let accounts: Vec<_> = accounts
		.into_iter()
		.filter(|account| register::is_writable(account, &ledger.ctx.route.entity_id))
		.collect();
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
	let active = remember_keyed(&scope, || existing.is_none().then_some(Side::To));
	let show_memo = remember_keyed(&scope, || !value.memo.is_empty());
	let from = accounts
		.iter()
		.find(|account| account.id.as_deref() == Some(&value.from));
	let to = accounts
		.iter()
		.find(|account| account.id.as_deref() == Some(&value.to));
	let from_code = from.map(|account| account.currency_code.as_str());
	let to_code = to.map(|account| account.currency_code.as_str());
	let foreign = from_code.zip(to_code).is_some_and(|(from, to)| from != to);
	let sent = from_code
		.and_then(|code| amount(&value.sent, code))
		.filter(|minor| *minor > 0);
	let received = to_code
		.and_then(|code| amount(&value.received, code))
		.filter(|minor| *minor > 0);
	let receipt = if foreign {
		received.map(TransferReceipt::Explicit)
	} else {
		Some(TransferReceipt::SameCurrency)
	};
	let input = if value.from != value.to && from.is_some() && to.is_some() {
		table::date(&value.date)
			.zip(sent)
			.zip(receipt)
			.map(|((day, sent), receipt)| {
				let mut input = TransferInput::new(
					value.from.clone(),
					value.to.clone(),
					table::wire_day(day),
					sent,
					receipt,
				);
				input.memo = (!value.memo.trim().is_empty()).then(|| value.memo.trim().to_owned());
				if let Some(row) = existing {
					input.envelope_id = row.lines.first().and_then(|line| line.envelope_id.clone());
					input.status = row
						.transaction
						.status
						.unwrap_or(openbudget_serverpod_client::TransactionStatus::Uncleared);
				}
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
	let mut body = View().class("gap-3").child(
		View()
			.class("flex-row items-center justify-between")
			.child(calm::title(title))
			.child(
				ledger_layout::icon_button("Close transfer", Icon::Close)
					.on_press(move || close_button.close_sheet()),
			),
	);
	if accounts.len() < 2 {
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
		let result_message = sent.zip(from_code).zip(to).map(|((sent, code), to)| {
			format!("Transferred {} to {}.", budget_amount(sent, code), to.name)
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
		let reason = if from.is_none() || to.is_none() {
			Some("Choose two different accounts.".into())
		} else if sent.is_none() {
			Some("Type the amount that left the account.".into())
		} else if foreign && received.is_none() {
			Some("Type the amount that arrived in the other account.".into())
		} else if table::date(&value.date).is_none() {
			Some("Enter a date in YYYY-MM-DD format.".into())
		} else {
			ledger
				.busy()
				.then(|| "Resolve the pending transaction first.".into())
		};
		let rate = if foreign {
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
		} else {
			None
		};
		body = body
			.child(picker(
				Side::From,
				&accounts,
				&value.from,
				&value.to,
				active,
				move |id| {
					draft.update(|draft| {
						draft.from = id;
						draft.sent.clear();
					})
				},
			))
			.child(picker(
				Side::To,
				&accounts,
				&value.to,
				&value.from,
				active,
				move |id| {
					draft.update(|draft| {
						draft.to = id;
						draft.received.clear();
					})
				},
			))
			.child(labeled(
				&sent_label,
				field(&sent_label, &value.sent)
					.keyboard(calm_forms::amount_keyboard(from_code.unwrap_or_default()))
					.on_change(move |text| draft.update(|draft| draft.sent = text.to_owned())),
			))
			.children(foreign.then(|| {
				labeled(
					&received_label,
					field(&received_label, &value.received)
						.keyboard(calm_forms::amount_keyboard(to_code.unwrap_or_default()))
						.on_change(move |text| {
							draft.update(|draft| draft.received = text.to_owned())
						}),
				)
			}))
			.children(rate)
			.child(labeled(
				"Date",
				field("Date", &value.date)
					.on_change(move |text| draft.update(|draft| draft.date = text.to_owned())),
			))
			.child(
				calm_forms::disclosure("Memo", show_memo.get())
					.on_press(move || show_memo.set(!show_memo.get())),
			)
			.children(show_memo.get().then(|| {
				labeled(
					"Memo",
					field("Memo", &value.memo)
						.on_change(move |text| draft.update(|draft| draft.memo = text.to_owned())),
				)
			}))
			.child(calm::primary_with_reason(
				SketchPrimary(if existing.is_some() {
					"Save transfer"
				} else {
					"Transfer money"
				})
				.enabled(reason.is_none())
				.on_press({
					let save = save.clone();
					move || save()
				}),
				reason,
			))
			.on_key(move |key| {
				if key.key == "Enter" && (key.meta || key.ctrl) {
					save();
					EventOutcome::Handled
				} else {
					EventOutcome::Unhandled
				}
			});
	}
	ledger_layout::sheet(
		title,
		"register-transfer-sheet",
		super::FORM_PANEL,
		ledger_layout::pane(body),
		move || close.close_sheet(),
	)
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
