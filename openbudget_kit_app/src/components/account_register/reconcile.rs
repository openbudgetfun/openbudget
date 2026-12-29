//! Compare a dated statement, clear its outstanding entries and lock the match.

use leptoskit::native::EventOutcome;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use openbudget_api::ClearanceStatus;
use openbudget_api::ReconcileResult;
use openbudget_api::TransactionQuery;
use openbudget_api::TransactionStatus;
use openbudget_api::TransactionView;
use openbudget_money::Sign;

use super::entry::field;
use super::entry::labeled;
use super::table::Ledger;
use super::table::{self};
use crate::components::balances::budget_amount;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use crate::components::number_field::Pad;
use crate::components::sketch::NumberLook;
use crate::components::sketch::SketchPrimary;
use crate::navigation;
use crate::services::tasks;
use crate::theme::*;

#[derive(Clone, Default)]
enum Phase {
	#[default]
	Entry,
	Checking,
	Mismatch {
		difference: i64,
		uncleared: Option<Vec<TransactionView>>,
	},
	Matched(String),
	Failed(String),
}

impl Phase {
	fn comparison(result: &ReconcileResult, adjustment_requested: bool, currency: &str) -> Self {
		if result.difference_minor != 0 && result.adjustment_transaction_id.is_none() {
			return if adjustment_requested {
				Self::Failed(
					"Could not add the adjustment. The statement is kept. Try again.".into(),
				)
			} else {
				Self::Mismatch {
					difference: result.difference_minor,
					uncleared: None,
				}
			};
		}
		let count = result.reconciled_count;
		let locked = if count == 1 {
			"1 cleared transaction is now locked.".into()
		} else {
			format!("{count} cleared transactions are now locked.")
		};
		let message = if result.adjustment_transaction_id.is_some() {
			format!(
				"Reconciled. Added an adjustment of {}. {locked}",
				budget_amount(result.difference_minor, currency)
			)
		} else {
			format!("Reconciled. {locked}")
		};
		Self::Matched(message)
	}
}

#[derive(Clone)]
struct Reconcile {
	ledger: Ledger,
	phase: RwSignal<Phase>,
	day: String,
	balance: Option<i64>,
}

/// A statement balance: an overdrawn or card account's is below zero.
fn statement_balance(currency: &str) -> Kind {
	Kind::money(currency, Sign::Signed)
}

impl Reconcile {
	fn run(&self, clear: Option<String>, adjustment: bool) {
		if self.ledger.busy() || matches!(self.phase.get_untracked(), Phase::Checking) {
			return;
		}
		let (Some(date), Some(balance), Some(id)) = (
			table::date(&self.day).map(table::wire_day),
			self.balance,
			self.ledger.account.id.clone(),
		) else {
			return;
		};
		let flow = self.clone();
		self.phase.set(Phase::Checking);
		tasks::spawn(async move {
			let session = &flow.ledger.ctx.session;
			if let Some(clear) = clear {
				let result = session
					.request(move |client, token| {
						let clear = clear.clone();
						async move {
							client
								.set_transaction_status(
									&token,
									&[clear.as_str()],
									ClearanceStatus::Cleared,
								)
								.await
						}
					})
					.await;
				if result.is_err() {
					let _ = flow.phase.try_set(Phase::Failed(
						"Could not clear that transaction. The statement is kept. Try again."
							.into(),
					));
					return;
				}
				flow.ledger.load(false);
				flow.ledger.refresh_balances();
				flow.ledger
					.ctx
					.memory
					.update(|state| state.announce("Cleared 1 transaction.".into()));
			}
			let account = id.clone();
			let statement = date.clone();
			let result = session
				.request(move |client, token| {
					let (account, statement) = (account.clone(), statement.clone());
					async move {
						client
							.reconcile(&token, &account, &statement, balance, adjustment)
							.await
					}
				})
				.await;
			let next = match result {
				Ok(result) => {
					Phase::comparison(&result, adjustment, &flow.ledger.account.currency_code)
				}
				Err(_) => {
					Phase::Failed(
						"Could not check the statement. Your entries are kept. Try again.".into(),
					)
				}
			};
			if let Phase::Matched(message) = &next {
				flow.ledger.load(false);
				flow.ledger.refresh_balances();
				flow.ledger
					.ctx
					.memory
					.update(|state| state.announce(message.clone()));
			}
			if let Phase::Mismatch { difference, .. } = next {
				let mut query = TransactionQuery::new(&flow.ledger.ctx.route.entity_id);
				query.account_id = Some(id);
				query.to_date = Some(date);
				query.status = Some(TransactionStatus::Uncleared);
				let mut rows = Vec::new();
				loop {
					let found = session
						.request(|client, token| {
							let query = query.clone();
							async move { client.list_transactions(&token, &query).await }
						})
						.await;
					let Ok(page) = found else {
						let _ = flow.phase.try_set(Phase::Mismatch {
							difference,
							uncleared: None,
						});
						return;
					};
					rows.extend(page.items);
					if page.next_cursor.is_none() || query.cursor == page.next_cursor {
						break;
					}
					query.cursor = page.next_cursor;
				}
				let _ = flow.phase.try_set(Phase::Mismatch {
					difference,
					uncleared: Some(rows),
				});
			} else {
				let _ = flow.phase.try_set(next);
			}
		});
	}
}

pub(super) fn sheet(ledger: &Ledger) -> Element {
	let scope = (ledger.ctx.session.generation(), &ledger.account.id);
	let day = remember_keyed(&scope, crate::services::initial_date);
	let statement = remember_keyed(&scope, String::new);
	let phase = remember_keyed(&scope, Phase::default);
	let value = phase.get();
	let code = &ledger.account.currency_code;
	let typed = statement.get();
	let balance = NumberField::new(
		&scope,
		statement_balance(code),
		move || statement.try_get_untracked(),
		move |text| {
			// The figure being checked stays as it was sent.
			let checking = |phase: &Phase| matches!(phase, Phase::Checking);
			if phase.try_with_untracked(checking) == Some(false) {
				statement.set(text);
				phase.set(Phase::Entry);
			}
		},
	);
	let flow = Reconcile {
		ledger: ledger.clone(),
		phase,
		day: day.get(),
		balance: balance.value(&typed).ok(),
	};
	let close = ledger.ctx.clone();
	let close_button = close.clone();
	let checking = matches!(value, Phase::Checking);
	let already_done = matches!(value, Phase::Matched(_));
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(calm::sheet_title("Reconcile"))
		.child(
			ledger_layout::icon_button("Close reconcile", Icon::Close)
				.on_press(move || close_button.close_sheet()),
		);
	let mut body = View().class("gap-3");
	let footer;
	let mut submit_key = None;
	if let Phase::Matched(message) = value {
		let finish = close.clone();
		body = body.child(Text(message).role(Role::Status));
		footer = SketchPrimary("Done").on_press(move || finish.close_sheet());
	} else {
		let statement_label = format!("Statement balance · {code}");
		let check = flow.clone();
		let submit = flow.clone();
		let reason = if checking {
			Some("Checking the statement…".into())
		} else if flow.balance.is_none() {
			Some(
				balance
					.sum_problem(&typed)
					.unwrap_or_else(|| "Enter the balance shown on your statement.".into()),
			)
		} else if table::date(&flow.day).is_none() {
			Some("Enter a statement date in YYYY-MM-DD format.".into())
		} else {
			ledger
				.busy()
				.then(|| "Resolve the pending transaction first.".into())
		};
		let date = labeled(
			"Statement date",
			field("Statement date", &flow.day)
				.unavailable(checking.then_some("Checking the statement…"))
				.on_change(move |value| {
					day.set(value.to_owned());
					phase.set(Phase::Entry);
				}),
		);
		body = body.child(
			Heading(2, "What does your bank say the balance is?")
				.class(DISPLAY)
				.class("text-lg"),
		);
		body = if navigation::table_width() {
			body.child(balance.editor(
				&statement_label,
				NumberLook {
					symbol: "",
					hero: false,
					seed: 71,
				},
				&typed,
				checking.then_some("Checking the statement…"),
				|input| {
					input.placeholder(format!(
						"{}0.00",
						openbudget_money::currency_symbol_for_code(code)
					))
				},
			))
			.child(date)
		} else {
			// The date is the one text field, so it comes first, in the top
			// of the sheet above the system keyboard; the balance is typed
			// on the app keypad below it.
			let submit_pad = flow.clone();
			let ready = reason.is_none();
			let pad = balance.pad(
				Pad {
					label: &statement_label,
					..Pad::default()
				},
				&typed,
				move || {
					if ready {
						submit_pad.run(None, false);
					}
				},
				None,
			);
			body.child(date).child(
				View()
					.class("gap-1")
					.child(Text(statement_label.clone()).class("text-sm font-semibold"))
					.child(pad),
			)
		};
		footer = calm::primary_with_reason(
			SketchPrimary("Check balance")
				.enabled(reason.is_none())
				.on_press({
					let balance = balance.clone();
					move || {
						if balance.settle() {
							check.run(None, false);
						}
					}
				}),
			reason,
		);
		submit_key = Some(move |key: &leptoskit::native::KeyPress| {
			if key.key == "Enter" && (key.meta || key.ctrl) {
				if balance.settle() {
					submit.run(None, false);
				}
				EventOutcome::Handled
			} else {
				EventOutcome::Unhandled
			}
		});
		if let Phase::Mismatch {
			difference,
			uncleared,
		} = value
		{
			let adjustment = flow.clone();
			let figure = budget_amount(difference, code);
			body = body.child(calm::headline("Difference", &figure)).child(
				Text("Tick off any transactions you can see on your statement.").class("text-sm"),
			);
			match uncleared {
				Some(rows) if rows.is_empty() => {
					body = body.child(
						Text("There are no uncleared transactions through this date.")
							.class("text-sm"),
					);
				}
				Some(rows) => {
					body = body.children(rows.into_iter().filter_map(|row| {
						let id = row.transaction.id.clone()?;
						let check = flow.clone();
						let name = table::title(&row);
						let amount =
							budget_amount(row.transaction.amount_minor, &row.account_currency_code);
						Some(
							View()
								.class("relative min-h-11 flex-row items-center gap-3 px-2")
								.child(calm::row_rule(calm::Rule::Light))
								.child(
									Checkbox(false)
										.aria_label(format!("Clear {name}, {amount}"))
										.on_toggle(move |_| check.run(Some(id.clone()), false)),
								)
								.child(Text(name).class("min-w-0 flex-1 text-sm"))
								.child(Text(amount).class(FIGURES)),
						)
					}));
				}
				None => {
					body = body.child(
						Text(
							"Could not load uncleared transactions. Your statement is kept. Check the balance again.",
						)
						.class("text-sm"),
					);
				}
			}
			body = body.child(
				calm::action(format!("Add an adjustment of {figure}"))
					.on_press(move || adjustment.run(None, true)),
			);
		} else if let Phase::Failed(error) = value {
			body = body.child(Text(error).role(Role::Alert).class("text-sm"));
		}
	}
	let sheet = ledger_layout::sheet(
		"Reconcile",
		"register-reconcile-sheet",
		ledger_layout::Form::Full,
		ledger_layout::Parts::new(ledger_layout::pane(body))
			.header(header)
			.footer(footer),
		move || {
			if !checking || already_done {
				close.close_sheet();
			}
		},
	);
	match submit_key {
		Some(submit) => sheet.on_key(submit),
		None => sheet,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn statements_can_have_a_negative_balance() {
		let read = |text, currency| statement_balance(currency).value(text, 0).ok();
		assert_eq!(read("-25.42", "GBP"), Some(-2542));
		assert_eq!(read("0", "GBP"), Some(0));
		assert_eq!(read("-25.2", "JPY"), None);
	}

	#[test]
	fn comparison_only_completes_when_matched_or_adjustment_returned() {
		let mut result = ReconcileResult {
			cleared_balance_minor: 1000,
			difference_minor: -250,
			adjustment_transaction_id: None,
			reconciled_count: 0,
		};
		assert!(matches!(
			Phase::comparison(&result, false, "GBP"),
			Phase::Mismatch {
				difference: -250,
				uncleared: None
			}
		));
		assert!(matches!(
			Phase::comparison(&result, true, "GBP"),
			Phase::Failed(_)
		));
		result.difference_minor = 0;
		result.reconciled_count = 1;
		assert!(
			matches!(Phase::comparison(&result, false, "GBP"), Phase::Matched(message)
			if message == "Reconciled. 1 cleared transaction is now locked.")
		);
		result.difference_minor = -250;
		result.adjustment_transaction_id = Some("adjustment".into());
		assert!(
			matches!(Phase::comparison(&result, true, "GBP"), Phase::Matched(message)
			if message.contains("-£2.50"))
		);
	}
}
