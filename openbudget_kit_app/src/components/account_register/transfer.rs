//! A linked transfer between open transaction accounts in the user's budgets.

use chrono::Datelike;
use leptoskit::native::EventOutcome;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_skribble::ink::tone_class;
use openbudget_money::currency_symbol_for_code;
use openbudget_api::Account;
use openbudget_api::FxQuoteView;
use openbudget_api::TransactionView;
use openbudget_api::TransferInput;
use openbudget_api::TransferReceipt;

use super::changes::Change;
use super::changes::Mutation;
use super::entry::amount;
use super::table::Ledger;
use super::table::{self};
use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use crate::components::sketch::NumberLook;
use openbudget_money::Sign;
use crate::components::balances::budget_amount;
use crate::components::balances::account_figure;
use crate::components::calm;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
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
		.unwrap_or(openbudget_api::TransactionStatus::Uncleared);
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
	chosen: &str,
	other: Option<&Account>,
	entity_id: &str,
	active: RwSignal<Option<Side>>,
	pick: impl Fn(String) + Send + Sync + Clone + 'static,
) -> Element {
	let label = side.label();
	let open = active.get() == Some(side);
	let picked = accounts
		.iter()
		.find(|choice| choice.account.id.as_deref() == Some(chosen))
		.map(|choice| format!("{} · {}", choice.account.name, choice.account.currency_code));
	// With nothing chosen and the accounts already listed, the list is the
	// question: a row saying "Choose account" above it would ask twice.
	let head = match (&picked, open) {
		(None, true) => Text(label.to_owned())
			.class("pt-3 text-base font-bold")
			.test_id(format!("register-transfer-{label}-heading")),
		_ => {
			let value = picked.unwrap_or_else(|| "Choose account".into());
			calm_forms::picker_row(label, &value)
				.aria_expanded(open)
				.on_press(move || {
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
				let selected = chosen == id;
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
					crate::components::balances::owed_or(
						&account.kind,
						account.balance_minor,
						&account.currency_code,
						|minor, code| openbudget_money::format_minor_for_code(minor, code),
					)
				);
				let icon = match account.kind.as_str() {
					"checking" => Icon::Accounts,
					"savings" => Icon::PiggyBank,
					"creditCard" => Icon::Card,
					"cash" => Icon::Banknote,
					_ => Icon::Wallet,
				};
				// Another budget's account says whose it is on the card.
				let elsewhere = (account.entity_id != entity_id).then_some(choice.budget.as_str());
				Some(
					calm_forms::choice_card_row(
						&account.name,
						&description,
						icon,
						crate::theme::hue_for(&account.name),
						elsewhere,
						selected,
					)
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
					.unwrap_or(openbudget_api::TransactionStatus::Uncleared);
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
	let mut body = View().class("gap-3").child(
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
		let submit_label = if existing.is_some() {
			"Save transfer".into()
		} else {
			// The button says the whole move, so it reads back what is about
			// to happen: "Transfer £250.00 to Marcus savings".
			match (sent.zip(from_code), to) {
				(Some((amount, code)), Some(to)) => {
					format!("Transfer {} to {}", budget_amount(amount, code), to.name)
				}
				(Some((amount, code)), None) => format!("Transfer {}", budget_amount(amount, code)),
				(None, _) => "Transfer money".into(),
			}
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
					.class(crate::theme::TEXT_INK_3)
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
						crate::components::calendar::date_label(rate_day)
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
		body = body
			.child(picker(
				Side::From,
				accounts,
				&value.from,
				to,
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
				&value.to,
				from,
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
			.children(outcome(from, to, sent, if foreign {
				received.or(estimated.map(|(minor, _)| minor))
			} else {
				sent
			}, existing.is_some()))
			.child(
				NumberField::of(
					&"transfer-sent",
					Kind::money(from_code.unwrap_or_default(), Sign::Unsigned),
					&value.sent,
					move |text| draft.update(|draft| draft.sent = text),
				)
				.field(
					&sent_label,
					NumberLook {
						symbol: &from_code.map(currency_symbol_for_code).unwrap_or_default(),
						hero: true,
						seed: 41,
					},
					&value.sent,
					"0.00",
					None,
					None,
				),
			)
			.children(foreign.then(|| {
				NumberField::of(
					&"transfer-received",
					Kind::money(to_code.unwrap_or_default(), Sign::Unsigned),
					&received_text,
					move |text| {
						draft.update(|draft| draft.received = (!text.is_empty()).then_some(text))
					},
				)
				.field(
					&received_label,
					NumberLook::plain(43),
					&received_text,
					&received_label,
					None,
					None,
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
			))
			.child(calm::primary_with_reason(
				SketchPrimary(submit_label)
					.enabled(reason.is_none())
					.on_press({
						let save = save.clone();
						move || save()
					}),
				// An untouched form dims its button rather than opening
				// with a complaint.
				reason.filter(|_| !value.sent.is_empty()),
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
		ledger_layout::Form::Full,
		ledger_layout::Parts::titled(body),
		move || close.close_sheet(),
	)
}

/// The two accounts side by side, each on a sticker in its own colour with
/// an arrow between them: what each holds now and, once an amount is typed,
/// what it will hold after. An edit already counts in both balances, so it
/// shows them as they are.
fn outcome(
	from: Option<&Account>,
	to: Option<&Account>,
	sent: Option<i64>,
	arrives: Option<i64>,
	editing: bool,
) -> Option<Element> {
	let (from, to) = (from?, to?);
	let (sent, arrives) = if editing { (None, None) } else { (sent, arrives) };
	let side = |caption: &str, account: &Account, change: Option<i64>, pen, seed| {
		let now = account_figure(&account.kind, account.balance_minor, &account.currency_code);
		let after = change.map(|change| {
			account_figure(
				&account.kind,
				account.balance_minor.saturating_add(change),
				&account.currency_code,
			)
		});
		crate::components::sketch::sticker(
			crate::theme::hue_for(&account.name),
			seed,
			// One line each: the name, then what it will hold, in the
			// pen of the way money moves, or what it holds now.
			View()
				.class("min-w-0 flex-row items-center gap-2 px-3 py-1.5")
				.aria_label(match &after {
					Some(after) => format!("{caption} {}: {now} becomes {after}", account.name),
					None => format!("{caption} {}: {now}", account.name),
				})
				.child(
					Text(account.name.clone())
						.aria_hidden(true)
						.class("min-w-0 flex-1 truncate text-sm font-semibold"),
				)
				.child(
					Text(after.clone().unwrap_or_else(|| now.clone()))
						.aria_hidden(true)
						.class(FIGURES)
						.class("shrink-0 text-base")
						.class(tone_class("text", if after.is_some() { pen } else { INK })),
				),
		)
		.class("min-w-0 flex-1 basis-0")
	};
	Some(
		View()
			.role(leptoskit::native::Role::Status)
			.test_id("register-transfer-outcome")
			.aria_label(match sent {
				Some(_) => "After this transfer".to_owned(),
				None => format!("From {} to {}", from.name, to.name),
			})
			.class("flex-row items-center gap-2")
			.child(side("From", from, sent.map(|sent| -sent), OVERSPENT_PEN, 141))
			.child(Icon::ArrowRight.draw("size-5 shrink-0", INK_2))
			.child(side("To", to, arrives, FUNDED_PEN, 143)),
	)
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
