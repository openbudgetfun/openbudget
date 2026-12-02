//! On-budget accounts and their transaction register.
use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_l10n::Translations;
use leptoskit_router::Route;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::TransactionInput;
use openbudget_serverpod_client::TransactionLineInput;
use openbudget_serverpod_client::TransactionView;

use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::labeled_editor;
use crate::routes::Import;
use crate::routes::Login;
use crate::routes::More;
use crate::routes::Navigation;
use crate::routes::Transfer;
use crate::services::register;
use crate::services::session;
use crate::services::tasks;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Accounts {
	pub entity_id: String,
	pub initial_account_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct SplitLine {
	amount: String,
	envelope: String,
}

fn load_accounts(
	session: session::Session,
	navigation: Navigation,
	entity: String,
	accounts: RwSignal<Vec<Account>>,
	status: RwSignal<String>,
	busy: RwSignal<bool>,
) {
	if busy.get() {
		return;
	}
	let crate::routes::Route::Accounts(expected) = navigation.current() else {
		return;
	};
	let generation = session.generation();
	busy.set(true);
	tasks::spawn(async move {
		let result = session
			.request(move |client, token| {
				let entity = entity.clone();
				async move { client.list_accounts(&token, &entity).await }
			})
			.await;
		if navigation.current() != expected.clone().into() || busy.try_get_untracked().is_none() {
			return;
		}
		if matches!(result, Err(session::SessionError::SignedOut)) && !session.is_signed_in() {
			navigation.replace(Login);
			return;
		}
		if session.generation() != generation {
			return;
		}
		busy.set(false);
		match result {
			Ok(items) => {
				accounts.set(
					items
						.into_iter()
						.filter(|a| {
							register::is_writable(a, &expected.entity_id)
								&& (a.on_budget || a.id == expected.initial_account_id)
						})
						.collect(),
				);
				status.set(String::new());
			}
			Err(_) => status.set("Could not load accounts.".into()),
		}
	});
}

fn load_register(
	session: session::Session,
	navigation: Navigation,
	entity: String,
	account: Account,
	rows: RwSignal<Vec<TransactionView>>,
	cursor: RwSignal<Option<String>>,
	status: RwSignal<String>,
	busy: RwSignal<bool>,
	append: bool,
	selected: RwSignal<Option<Account>>,
) {
	if busy.get() {
		return;
	}
	let Some(account_id) = account.id else {
		return;
	};
	let next = if append { cursor.get() } else { None };
	if append && next.is_none() {
		return;
	}
	let expected_route = navigation.current();
	let generation = session.generation();
	busy.set(true);
	tasks::spawn(async move {
		let expected = account_id.clone();
		let result = session
			.request(move |client, token| {
				let (entity, account_id, next) = (entity.clone(), account_id.clone(), next.clone());
				async move {
					client
						.transaction_page(&token, &entity, &account_id, next.as_deref())
						.await
				}
			})
			.await;
		if navigation.current() != expected_route || busy.try_get_untracked().is_none() {
			return;
		}
		if matches!(result, Err(session::SessionError::SignedOut)) && !session.is_signed_in() {
			navigation.replace(Login);
			return;
		}
		if session.generation() != generation {
			return;
		}
		if selected.get().and_then(|a| a.id).as_deref() != Some(&expected) {
			return;
		}
		busy.set(false);
		match result {
			Ok(page) => {
				let mut all = if append { rows.get() } else { Vec::new() };
				all.extend(page.items);
				rows.set(all);
				cursor.set(page.next_cursor);
				status.set(String::new());
			}
			Err(_) => status.set("Could not load transactions.".into()),
		}
	});
}

#[component]
pub fn Page(route: &Accounts, navigation: &Navigation) -> Element {
	let messages =
		openbudget_messages::AppTranslations::messages(&leptoskit_l10n::__private::locale("en"));
	let Some(session) = session::current() else {
		return Text("The server URL is invalid.");
	};
	if !session.is_signed_in() {
		let nav = navigation.clone();
		return View()
			.child(Text("Sign in to see your accounts."))
			.child(SketchButton("Sign in").on_press(move || nav.replace(Login)));
	}
	let key = &(
		route.entity_id.as_str(),
		route.initial_account_id.as_deref(),
		session.generation(),
	);
	let accounts = remember_keyed(key, Vec::<Account>::new);
	let selected = remember_keyed(key, || None::<Account>);
	let rows = remember_keyed(key, Vec::<TransactionView>::new);
	let cursor = remember_keyed(key, || None::<String>);
	let status = remember_keyed(key, String::new);
	let account_status = remember_keyed(key, String::new);
	let loading = remember_keyed(key, || false);
	let account_loading = remember_keyed(key, || false);
	let working = remember_keyed(key, || false);
	let name = remember_keyed(key, String::new);
	let currency = remember_keyed(key, String::new);
	let kind = remember_keyed(key, || "checking".to_owned());
	let description = remember_keyed(key, String::new);
	let amount = remember_keyed(key, String::new);
	let date = remember_keyed(key, String::new);
	let date_picker = crate::components::calendar::DatePicker::new(key);
	let envelope = remember_keyed(key, String::new);
	let splits = remember_keyed(key, Vec::<SplitLine>::new);
	let fx_rate = remember_keyed(key, String::new);
	let envelopes = remember_keyed(key, Vec::<(String, String)>::new);
	let expense = remember_keyed(key, || true);
	let confirmation = remember_keyed(key, String::new);
	let adding_account = remember_keyed(key, || false);
	let adding_transaction = remember_keyed(key, || false);
	// Focus returns to these buttons when Escape closes the form they opened.
	let account_opener = FocusRequest::new();
	let transaction_opener = FocusRequest::new();
	let more_details = remember_keyed(key, || false);
	let envelope_open = remember_keyed(key, || false);
	let selected_date = chrono::NaiveDate::parse_from_str(&date.get(), "%Y-%m-%d").ok();
	if let Some(calendar) =
		date_picker.render_optional("Choose transaction date", selected_date, move |day| {
			date.set(day.to_string());
			envelopes.set(Vec::new());
			envelope.set(String::new());
			splits.update(|lines| {
				for line in lines {
					line.envelope.clear();
				}
			});
			confirmation.set(String::new());
		}) {
		return calm::page(
			Some(calm::back(
				navigation,
				"More",
				More {
					entity_id: route.entity_id.clone(),
				},
			)),
			None,
			messages.account_list_title(),
			calendar,
		);
	}
	let entity = route.entity_id.clone();
	let start_session = session.clone();
	let start_nav = navigation.clone();
	let start_entity = entity.clone();
	let _started = remember_keyed(key, move || {
		load_accounts(
			start_session,
			start_nav,
			start_entity,
			accounts,
			account_status,
			account_loading,
		);
		true
	});
	if let Some(account_id) = route.initial_account_id.as_ref()
		&& let Some(account) = accounts
			.get()
			.into_iter()
			.find(|a| a.id.as_ref() == Some(account_id))
	{
		remember_keyed(key, || {
			selected.set(Some(account.clone()));
			load_register(
				session.clone(),
				navigation.clone(),
				entity.clone(),
				account,
				rows,
				cursor,
				status,
				loading,
				false,
				selected,
			);
		});
	}
	let mut list = View().role(Role::List);
	for account in accounts.get() {
		let balance =
			openbudget_money::format_minor_for_code(account.balance_minor, &account.currency_code);
		let is_selected = account.id.is_some() && selected.get().and_then(|a| a.id) == account.id;
		let session = session.clone();
		let nav = navigation.clone();
		let entity = entity.clone();
		list = list.child(
			calm_forms::account_row(&account.name, &balance, is_selected).on_press(move || {
				if working.get() || loading.get() {
					return;
				}
				selected.set(Some(account.clone()));
				adding_transaction.set(false);
				splits.set(Vec::new());
				envelope.set(String::new());
				rows.set(Vec::new());
				cursor.set(None);
				status.set(String::new());
				confirmation.set(String::new());
				load_register(
					session.clone(),
					nav.clone(),
					entity.clone(),
					account.clone(),
					rows,
					cursor,
					status,
					loading,
					false,
					selected,
				);
			}),
		);
	}
	let mut register = View().class("gap-3");
	let mut transactions = View().class("gap-3");
	if let Some(account) = selected.get() {
		register = register.child(calm::section_heading(&account.name));
		if loading.get() && rows.get().is_empty() {
			transactions = transactions.child(calm::status("Loading transactions…"));
		}
		if rows.get().is_empty() && !loading.get() && status.get().is_empty() {
			transactions = transactions.child(calm::empty(messages.transaction_empty(), None));
		}
		for row in rows.get() {
			let title = row
				.transaction
				.description
				.filter(|description| !description.trim().is_empty())
				.or_else(|| {
					row.transfer_peer.map(|peer| {
						let direction = if row.transaction.amount_minor < 0 {
							"to"
						} else {
							"from"
						};
						format!("Transfer {direction} {}", peer.account_name)
					})
				})
				.or(row.payee_name)
				.unwrap_or_else(|| "No description".into());
			transactions = transactions.child(calm::data_row(
				&title,
				Some(Text(calm_forms::display_date(&row.transaction.date)).class("text-sm")),
				&openbudget_money::format_minor_for_code(
					row.transaction.amount_minor,
					&row.account_currency_code,
				),
			));
		}
		if cursor.get().is_some() {
			let session = session.clone();
			let nav = navigation.clone();
			let entity = entity.clone();
			let account = account.clone();
			transactions = transactions.child(calm::action("Load more").on_press(move || {
				load_register(
					session.clone(),
					nav.clone(),
					entity.clone(),
					account.clone(),
					rows,
					cursor,
					status,
					loading,
					true,
					selected,
				)
			}));
		}
		let retry_session = session.clone();
		let retry_nav = navigation.clone();
		let retry_entity = entity.clone();
		let retry_account = account.clone();
		if status.get().starts_with("Could not load transactions") {
			transactions = transactions.child(calm::error_retry(status.get(), move || {
				load_register(
					retry_session.clone(),
					retry_nav.clone(),
					retry_entity.clone(),
					retry_account.clone(),
					rows,
					cursor,
					status,
					loading,
					false,
					selected,
				)
			}));
		}
	}
	if selected.get().is_some_and(|account| account.on_budget)
		&& !adding_transaction.get()
		&& !adding_account.get()
	{
		register = register.child(
			SketchPrimary("Add transaction")
				.focus_on(transaction_opener)
				.on_press(move || {
					adding_account.set(false);
					adding_transaction.set(true);
				}),
		);
	}
	if let Some(account) = selected
		.get()
		.filter(|account| account.on_budget && adding_transaction.get())
	{
		let category_session = session.clone();
		let category_nav = navigation.clone();
		let category_entity = entity.clone();
		let mut categories = View().class("gap-3");
		for (id, label) in envelopes.get() {
			categories = categories.child(calm::action(label).on_press(move || {
				envelope.set(id.clone());
				envelope_open.set(false);
				confirmation.set(String::new());
			}));
		}
		let session = session.clone();
		let submit_nav = navigation.clone();
		let entity = entity.clone();
		let decimals = openbudget_money::currency_decimals_for_code(&account.currency_code);
		let mut split_editor = View().class("gap-3");
		if expense.get() {
			let lines = splits.get();
			if lines.is_empty() {
				split_editor = split_editor.child(
					calm::action(messages.lines_editor_split()).on_press(move || {
						if let Some(value) =
							openbudget_money::parse_minor_units(&amount.get(), decimals)
								.filter(|v| *v > 0)
						{
							splits.set(vec![SplitLine {
								amount: openbudget_money::format_minor_units(value, decimals),
								envelope: envelope.get(),
							}]);
							confirmation.set(String::new());
						}
					}),
				);
			} else {
				let remaining = openbudget_money::parse_minor_units(&amount.get(), decimals)
					.and_then(|total| {
						lines.iter().try_fold(total, |remaining, line| {
							remaining.checked_sub(openbudget_money::parse_minor_units(
								&line.amount,
								decimals,
							)?)
						})
					});
				if let Some(remaining) = remaining {
					split_editor = split_editor.child(Text(format!(
						"{}: {}",
						messages.split_remaining_label(),
						openbudget_money::format_minor_for_code(remaining, &account.currency_code)
					)));
				}
				for (index, line) in lines.iter().enumerate() {
					let label = messages.lines_editor_line_amount((index + 1) as i64);
					split_editor = split_editor.child(labeled_editor(
						&label,
						TextInput()
							.aria_label(label.clone())
							.keyboard(calm_forms::amount_keyboard(&account.currency_code))
							.value(line.amount.clone())
							.on_change(move |v| {
								splits.update(|lines| {
									if let Some(line) = lines.get_mut(index) {
										line.amount = v.to_owned();
									}
								});
								confirmation.set(String::new());
							}),
						1,
					));
					let category = envelopes
						.get()
						.iter()
						.find(|(id, _)| *id == line.envelope)
						.map(|(_, name)| name.clone())
						.unwrap_or_else(|| "Uncategorised".into());
					split_editor =
						split_editor.child(Text(format!("Line {}: {category}", index + 1)));
					for (id, name) in envelopes.get() {
						split_editor = split_editor.child(
							calm::action(format!("Line {}: {name}", index + 1)).on_press(
								move || {
									splits.update(|lines| {
										if let Some(line) = lines.get_mut(index) {
											line.envelope = id.clone();
										}
									});
									confirmation.set(String::new());
								},
							),
						);
					}
					split_editor = split_editor
						.child(
							calm::action(format!("Uncategorise line {}", index + 1)).on_press(
								move || {
									splits.update(|lines| {
										if let Some(line) = lines.get_mut(index) {
											line.envelope.clear();
										}
									});
									confirmation.set(String::new());
								},
							),
						)
						.child(calm::action(format!("Remove line {}", index + 1)).on_press(
							move || {
								splits.update(|lines| {
									if index < lines.len() {
										lines.remove(index);
									}
								});
								confirmation.set(String::new());
							},
						));
				}
				split_editor = split_editor.child(
					calm::action(messages.lines_editor_add_line()).on_press(move || {
						splits.update(|lines| {
							lines.push(SplitLine {
								amount: "0".into(),
								envelope: String::new(),
							})
						});
						confirmation.set(String::new());
					}),
				);
			}
		}
		let amount_keyboard = calm_forms::amount_keyboard(&account.currency_code);
		let save_transaction = std::sync::Arc::new(move || {
			if working.get() {
				return;
			}
			let Some(account_id) = account.id.clone() else {
				return;
			};
			let Some(value) = openbudget_money::parse_minor_units(
				&amount.get(),
				openbudget_money::currency_decimals_for_code(&account.currency_code),
			)
			.filter(|v| *v > 0) else {
				status.set("Enter a valid amount.".into());
				return;
			};
			let value = if expense.get() { -value } else { value };
			let text = description.get().trim().to_owned();
			let date_text = date.get();
			let Ok(day) = chrono::NaiveDate::parse_from_str(&date_text, "%Y-%m-%d") else {
				status.set("Enter a description and valid date (YYYY-MM-DD).".into());
				return;
			};
			if text.is_empty() {
				status.set("Enter a description and valid date (YYYY-MM-DD).".into());
				return;
			}
			let date_wire = format!("{}T00:00:00.000Z", day.format("%Y-%m-%d"));
			let draft_amount = amount.get();
			let draft_envelope = envelope.get();
			let draft_fx = fx_rate.get();
			let draft_splits = splits.get();
			let fingerprint = format!(
				"{account_id}|{date_wire}|{value}|{text}|{}|{}|{:?}",
				envelope.get(),
				fx_rate.get(),
				draft_splits
			);
			let confirmed = confirmation.get() == fingerprint;
			let lines = if expense.get() && !draft_splits.is_empty() {
				let mut total = 0i64;
				let mut inputs = Vec::new();
				for line in &draft_splits {
					let Some(part) = openbudget_money::parse_minor_units(&line.amount, decimals)
						.filter(|part| *part > 0)
					else {
						status.set("Enter valid split amounts.".into());
						return;
					};
					let Some(sum) = total.checked_add(part) else {
						status.set("Enter valid split amounts.".into());
						return;
					};
					total = sum;
					inputs.push(TransactionLineInput::new(
						-part,
						(!line.envelope.is_empty()).then(|| line.envelope.clone()),
					));
				}
				if total != -value {
					status.set(messages.split_mismatch_error().into());
					return;
				}
				inputs
			} else if expense.get() && !envelope.get().trim().is_empty() {
				vec![TransactionLineInput::new(
					value,
					Some(envelope.get().trim().to_owned()),
				)]
			} else {
				Vec::new()
			};
			let mut input =
				TransactionInput::new(account_id.clone(), date_wire.clone(), value, text, lines);
			if !fx_rate.get().trim().is_empty() {
				input.fx_rate = Some(fx_rate.get().trim().to_owned());
			}
			let session = session.clone();
			let nav = submit_nav.clone();
			let expected_route = nav.current();
			let generation = session.generation();
			let entity = entity.clone();
			let account = account.clone();
			working.set(true);
			status.set(String::new());
			tasks::spawn(async move {
				if !confirmed && value < 0 {
					let duplicates = session
						.request(move |client, token| {
							let (account_id, date_wire) = (account_id.clone(), date_wire.clone());
							async move {
								client
									.find_duplicates(&token, &account_id, &date_wire, value)
									.await
							}
						})
						.await;
					if nav.current() != expected_route {
						return;
					}
					if description.get().trim() != input.description
						|| date.get() != date_text
						|| amount.get() != draft_amount
						|| envelope.get() != draft_envelope
						|| fx_rate.get() != draft_fx
						|| splits.get() != draft_splits
						|| selected.get().and_then(|a| a.id) != account.id
						|| !expense.get()
					{
						working.set(false);
						status.set("The entry changed. Review it and save again.".into());
						return;
					}
					match duplicates {
						Ok(items) if !items.is_empty() => {
							confirmation.set(fingerprint);
							status.set(format!(
								"Possible duplicate: {} similar transaction(s). Press Save again to continue.",
								items.len()
							));
							working.set(false);
							return;
						}
						Err(_) => {
							status.set("Could not check for duplicates. Please try again.".into());
							working.set(false);
							return;
						}
						_ => {}
					}
				}
				let result = register::save(&session, generation, input).await;
				if nav.current() != expected_route
					|| session.generation() != generation
					|| working.try_get_untracked().is_none()
				{
					return;
				}
				working.set(false);
				match result {
					Ok(_) => {
						amount.set(String::new());
						description.set(String::new());
						confirmation.set(String::new());
						splits.set(Vec::new());
						accounts.set(Vec::new());
						load_accounts(
							session.clone(),
							nav.clone(),
							entity.clone(),
							accounts,
							account_status,
							account_loading,
						);
						load_register(
							session, nav, entity, account, rows, cursor, status, loading, false,
							selected,
						);
					}
					Err(_) => status.set("Could not save transaction. Please try again.".into()),
				}
			});
		});
		register = register
			.child(Text("Type").class("font-semibold"))
			.child(calm_forms::choice_group(
				"Type",
				[
					calm_forms::choice(messages.transaction_filter_expense(), expense.get())
						.on_press(move || {
							expense.set(true);
							confirmation.set(String::new());
						}),
					calm_forms::choice(messages.transaction_filter_income(), !expense.get())
						.on_press(move || {
							expense.set(false);
							confirmation.set(String::new());
						}),
				],
			))
			.child(labeled_editor(
				messages.transaction_description_label(),
				calm_forms::submits(
					TextInput()
						.aria_label(messages.transaction_description_label())
						.value(description.get())
						.on_change(move |v| {
							description.set(v.to_owned());
							confirmation.set(String::new());
						}),
					{
						let save_transaction = save_transaction.clone();
						move || save_transaction()
					},
				),
				1,
			))
			.child(labeled_editor(
				messages.transaction_amount_label(),
				calm_forms::submits(
					TextInput()
						.aria_label(messages.transaction_amount_label())
						.keyboard(amount_keyboard)
						.value(amount.get())
						.on_change(move |v| {
							amount.set(v.to_owned());
							confirmation.set(String::new());
						}),
					{
						let save_transaction = save_transaction.clone();
						move || save_transaction()
					},
				),
				1,
			))
			.child(
				calm_forms::disclosure("More details", more_details.get())
					.on_press(move || more_details.set(!more_details.get())),
			)
			.children(more_details.get().then(|| {
				labeled_editor(
					"Exchange rate (optional)",
					calm_forms::submits(
						TextInput()
							.aria_label("Exchange rate")
							.keyboard(Keyboard::Decimal)
							.value(fx_rate.get())
							.on_change(move |v| {
								fx_rate.set(v.to_owned());
								confirmation.set(String::new());
							}),
						{
							let save_transaction = save_transaction.clone();
							move || save_transaction()
						},
					),
					1,
				)
			}))
			.child(calm_forms::required_date_picker(
				date_picker,
				messages.transaction_date_label(),
				selected_date,
			))
			.child(calm::action("Load envelopes for date").on_press(move || {
				if working.get() {
					return;
				}
				let Ok(day) = chrono::NaiveDate::parse_from_str(&date.get(), "%Y-%m-%d") else {
					status.set("Enter a valid date first.".into());
					return;
				};
				use chrono::Datelike;
				let month = day.year() * 100 + day.month() as i32;
				let session = category_session.clone();
				let nav = category_nav.clone();
				let entity = category_entity.clone();
				let expected_entity = entity.clone();
				let expected_route = nav.current();
				let expected_date = date.get();
				working.set(true);
				tasks::spawn(async move {
					let result = session
						.request(move |client, token| {
							let entity = entity.clone();
							async move { client.budget_month(&token, &entity, month).await }
						})
						.await;
					if nav.current() != expected_route {
						return;
					}
					working.set(false);
					if date.get() != expected_date {
						return;
					}
					match result {
						Ok(plan) if plan.month == month && plan.entity_id == expected_entity => {
							envelopes.set(
								plan.envelopes
									.into_iter()
									.filter_map(|e| e.envelope.id.map(|id| (id, e.envelope.name)))
									.collect(),
							);
							envelope.set(String::new());
							status.set(String::new());
						}
						_ => status.set("Could not load envelopes. Please try again.".into()),
					}
				});
			}))
			.child(
				calm_forms::picker_row(
					"Envelope",
					&envelopes
						.get()
						.iter()
						.find(|(id, _)| *id == envelope.get())
						.map(|(_, name)| name.clone())
						.unwrap_or_else(|| "Uncategorised".into()),
				)
				.aria_expanded(envelope_open.get())
				.on_press(move || envelope_open.set(!envelope_open.get())),
			)
			.children(
				(envelope_open.get() && !envelope.get().is_empty()).then(|| {
					calm::action("Uncategorise").on_press(move || {
						envelope.set(String::new());
						confirmation.set(String::new());
					})
				}),
			)
			.children(envelope_open.get().then_some(categories))
			.child(split_editor)
			.child(calm::action("Cancel").on_press(move || adding_transaction.set(false)))
			.child(
				SketchPrimary(if working.get() {
					"Saving…"
				} else {
					"Save transaction"
				})
				.on_press({
					let save_transaction = save_transaction.clone();
					move || save_transaction()
				}),
			);
	}
	register = register.child(transactions);
	let create_session = session.clone();
	let create_nav = navigation.clone();
	let retry_nav = navigation.clone();
	let create_entity = entity.clone();
	let transfer_nav = navigation.clone();
	let transfer = Transfer {
		entity_id: entity.clone(),
	};
	let import_nav = navigation.clone();
	let import = Import {
		entity_id: entity.clone(),
	};
	let retry_session = session;
	let retry_entity = entity;
	let save_account = std::sync::Arc::new(move || {
		if working.get() || account_loading.get() {
			return;
		}
		let name_value = name.get().trim().to_owned();
		let code = openbudget_money::normalize_currency_code(&currency.get());
		let kind = kind.get();
		if name_value.is_empty() || openbudget_money::currency_for_code(&code).is_none() {
			status.set("Enter an account name and supported currency code.".into());
			return;
		}
		let session = create_session.clone();
		let nav = create_nav.clone();
		let entity = create_entity.clone();
		let expected_route = nav.current();
		working.set(true);
		tasks::spawn(async move {
			let result = session
				.request(move |client, token| {
					let (entity, name_value, code, kind) = (
						entity.clone(),
						name_value.clone(),
						code.clone(),
						kind.clone(),
					);
					async move {
						client
							.create_on_budget_account(&token, &entity, &name_value, &kind, &code)
							.await
					}
				})
				.await;
			if nav.current() != expected_route {
				return;
			}
			working.set(false);
			match result {
				Ok(account) => {
					accounts.update(|a| a.push(account));
					name.set(String::new());
					adding_account.set(false);
					status.set(String::new());
				}
				Err(_) => status.set("Could not create account. Please try again.".into()),
			}
		});
	});
	let mut account_form = View()
		.class("gap-3")
		.child(calm::section_heading("Add account"))
		.child(labeled_editor(
			"Account name",
			calm_forms::submits(
				TextInput()
					.aria_label("Account name")
					.value(name.get())
					.on_change(move |v| name.set(v.to_owned())),
				{
					let save_account = save_account.clone();
					move || save_account()
				},
			),
			1,
		))
		.child(labeled_editor(
			"Currency code",
			calm_forms::submits(
				TextInput()
					.aria_label("Currency code")
					.value(currency.get())
					.on_change(move |v| currency.set(v.to_owned())),
				{
					let save_account = save_account.clone();
					move || save_account()
				},
			),
			1,
		))
		.child(Text("Account type").class("font-semibold"));
	let kinds = calm_forms::radio_group(
		"Account type",
		"",
		[
			("checking", "Checking"),
			("savings", "Savings"),
			("cash", "Cash"),
			("creditCard", "Credit card"),
		]
		.into_iter()
		.map(|(value, label)| {
			calm_forms::choice(label, kind.get() == value).on_press(move || kind.set(value.into()))
		}),
	);
	account_form = account_form
		.child(kinds)
		.child(
			SketchPrimary(if working.get() { "Creating…" } else { "Save" }).on_press({
				let save_account = save_account.clone();
				move || save_account()
			}),
		)
		.child(calm::action("Cancel").on_press(move || adding_account.set(false)));
	let mut content = View().class("gap-4");
	if !account_status.get().is_empty() {
		content = content.child(calm::error_retry(account_status.get(), move || {
			load_accounts(
				retry_session.clone(),
				retry_nav.clone(),
				retry_entity.clone(),
				accounts,
				account_status,
				account_loading,
			)
		}));
	}
	if !status.get().is_empty() && !status.get().starts_with("Could not load transactions") {
		content = content.child(Text(status.get()));
	}
	if account_loading.get() && accounts.get().is_empty() {
		content = content.child(calm::status("Loading accounts…"));
	}
	if accounts.get().is_empty() && !account_loading.get() && account_status.get().is_empty() {
		content = content.child(calm::empty("No accounts yet", None));
	}
	let mut actions = View();
	actions = actions
		.child(
			calm::action("Transfer ›")
				.aria_label("Transfer")
				.enabled(!working.get() && !account_loading.get() && !loading.get())
				.on_press(move || {
					if !working.get() && !account_loading.get() && !loading.get() {
						transfer_nav.navigate(transfer.clone());
					}
				}),
		)
		.child(
			calm::action("Import transactions ›")
				.aria_label("Import transactions")
				.enabled(!working.get() && !account_loading.get() && !loading.get())
				.on_press(move || {
					if !working.get() && !account_loading.get() && !loading.get() {
						import_nav.navigate(import.clone());
					}
				}),
		);
	if adding_account.get() {
		actions = actions.child(account_form);
	} else {
		actions = actions.child(
			calm::action("Add account")
				.focus_on(account_opener)
				.on_press(move || {
					adding_transaction.set(false);
					adding_account.set(true);
				}),
		);
	}
	content = content.child(list).child(actions).child(register);
	let content = calm::closes_on_escape(content, None, move || {
		if adding_transaction.get_untracked() {
			adding_transaction.set(false);
			transaction_opener.request();
			return true;
		}
		if adding_account.get_untracked() {
			adding_account.set(false);
			account_opener.request();
			return true;
		}
		false
	});
	calm::page(
		Some(calm::back(
			navigation,
			"More",
			More {
				entity_id: route.entity_id.clone(),
			},
		)),
		None,
		messages.account_list_title(),
		content,
	)
}

#[cfg(test)]
mod tests {
	use std::sync::Arc;
	use std::sync::atomic::AtomicUsize;
	use std::sync::atomic::Ordering;

	use leptoskit::native::Role;
	use leptoskit_testing::Finder;
	use leptoskit_testing::Queries;
	use leptoskit_testing::WidgetTester;
	use openbudget_serverpod_client::AuthSuccess;
	use openbudget_serverpod_client::Client;
	use openbudget_serverpod_client::Environment;
	use reactive_graph::owner::Owner;
	use tokio::io::AsyncReadExt;
	use tokio::io::AsyncWriteExt;
	use tokio::net::TcpListener;

	use super::*;

	#[tokio::test(flavor = "current_thread")]
	async fn register_loads_and_prevents_double_submission() {
		tokio::task::LocalSet::new().run_until(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}/", listener.local_addr().unwrap());
            let writes = Arc::new(AtomicUsize::new(0));
            let observed = writes.clone();
            let pages = Arc::new(AtomicUsize::new(0));
            let server = tokio::spawn(async move {
                loop {
                    let (mut socket, _) = listener.accept().await.unwrap();
                    let observed = observed.clone();
                    let pages = pages.clone();
                    tokio::spawn(async move {
                        let mut data = Vec::new();
                        let header_end = loop {
                            let mut buf = [0; 4096];
                            let n = socket.read(&mut buf).await.unwrap();
                            if n == 0 { return; }
                            data.extend_from_slice(&buf[..n]);
                            if let Some(i) = data.windows(4).position(|s| s == b"\r\n\r\n") { break i + 4; }
                        };
                        let header = String::from_utf8_lossy(&data[..header_end]).into_owned();
                        let length: usize = header.lines().find_map(|line| { let (key, value) = line.split_once(':')?; key.eq_ignore_ascii_case("content-length").then(|| value.trim().parse().unwrap()) }).unwrap();
                        while data.len() < header_end + length { let mut buf = [0; 4096]; let n = socket.read(&mut buf).await.unwrap(); if n == 0 { return; } data.extend_from_slice(&buf[..n]); }
                        let path = header.lines().next().unwrap();
                        let account = serde_json::json!({"id":"a", "entityId":"e", "name":"Bank", "kind":"checking", "currencyCode":"JPY", "balanceSource":"transactions", "balanceMinor":500, "onBudget":true});
                        let row = serde_json::json!({"transaction":{"id":"t", "accountId":"a", "date":"2026-01-01T00:00:00.000Z", "amountMinor":-123, "description":"Lunch"}, "accountCurrencyCode":"JPY", "accountName":"Bank"});
                        let outgoing = serde_json::json!({"transaction":{"id":"out", "accountId":"a", "date":"2026-01-01T00:00:00.000Z", "amountMinor":-1}, "accountCurrencyCode":"JPY", "accountName":"Bank", "transferPeer":{"accountName":"Savings"}});
                        let incoming = serde_json::json!({"transaction":{"id":"in", "accountId":"a", "date":"2026-01-01T00:00:00.000Z", "amountMinor":1}, "accountCurrencyCode":"JPY", "accountName":"Bank", "transferPeer":{"accountName":"Wallet"}});
                        let payee = serde_json::json!({"transaction":{"id":"payee", "accountId":"a", "date":"2026-01-01T00:00:00.000Z", "amountMinor":-2}, "accountCurrencyCode":"JPY", "accountName":"Bank", "payeeName":"Market"});
                        let response = if path.starts_with("POST /account/list ") { serde_json::json!([account]) } else if path.starts_with("POST /account/create ") {
                            let body: serde_json::Value = serde_json::from_slice(&data[header_end..header_end + length]).unwrap();
                            assert_eq!(body["onBudget"], true);
                            assert_eq!(body["currencyCode"], "GBP");
                            serde_json::json!({"id":"b", "entityId":"e", "name":"New", "kind":"checking", "currencyCode":"GBP", "balanceSource":"transactions", "balanceMinor":0, "onBudget":true})
                        } else if path.starts_with("POST /budget/getMonth ") {
                            let envelope = |id, name| serde_json::json!({"envelope":{"id":id,"entityId":"e","categoryId":"c","name":name,"sortOrder":0,"isHidden":false,"createdAt":"2026-01-01","updatedAt":"2026-01-01"},"carryoverMinor":0,"allocatedMinor":0,"activityMinor":0,"availableMinor":0,"goalUnderfundedMinor":0});
                            serde_json::json!({"entityId":"e","month":202601,"currencyCode":"JPY","summary":{"month":202601,"incomeMinor":0,"uncategorizedMinor":0,"fxDifferenceMinor":0,"allocatedMinor":0,"activityMinor":0,"overspentLastMonthMinor":0,"assignedInFutureMinor":0,"readyToAssignMinor":0,"availableMinor":0},"categories":[],"envelopes":[envelope("food", "Food"),envelope("travel", "Travel")]})
                        } else if path.starts_with("POST /transaction/list ") { if pages.fetch_add(1, Ordering::SeqCst) == 0 { serde_json::json!({"items":"invalid"}) } else { serde_json::json!({"items":[row, outgoing, incoming, payee]}) } } else if path.starts_with("POST /transaction/findDuplicates ") { serde_json::json!([]) } else if path.starts_with("POST /transaction/create ") {
                            let body: serde_json::Value = serde_json::from_slice(&data[header_end..header_end + length]).unwrap();
                            assert_eq!(body["input"]["amountMinor"], -123);
                            assert_eq!(body["input"]["date"], "2026-01-01T00:00:00.000Z");
                            assert_eq!(body["input"]["lines"][0]["amountMinor"], -100);
                            assert_eq!(body["input"]["lines"][0]["envelopeId"], "food");
                            assert_eq!(body["input"]["lines"][1]["amountMinor"], -23);
                            assert_eq!(body["input"]["lines"][1]["envelopeId"], "travel");
                            observed.fetch_add(1, Ordering::SeqCst);
                            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                            row
                        } else { panic!("unexpected path: {path}") };
                        let body = response.to_string();
                        let reply = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                        socket.write_all(reply.as_bytes()).await.unwrap();
                    });
                }
            });
            let session = session::Session::new(Client::new(Environment::Dev, Some(&url)).unwrap());
            let credentials: AuthSuccess = serde_json::from_value(serde_json::json!({"authStrategy":"jwt", "token":"test", "authUserId":"user", "scopeNames":[]})).unwrap();
            session.sign_in(credentials);
            let owner = Owner::new();
            let screen = owner.with(|| { let screen = leptoskit::native::remember::ScreenState::new(); screen.provide(); screen });
            let navigation = Navigation::new(crate::routes::Route::Accounts(Accounts { entity_id: "e".into(), initial_account_id: None }));
            let mut tester = WidgetTester::new(move || owner.with(|| { session::install(Ok(session.clone())); screen.build(|| navigation.render()) }), 390.0, 3000.0).unwrap();
            for _ in 0..40 { tokio::time::sleep(std::time::Duration::from_millis(10)).await; tester.pump(); if tester.query_by_text("Bank").unwrap().is_some() { break; } }
            assert!(tester.query_by_text("Refresh accounts").unwrap().is_none());
            assert!(tester.query_by_text("Retry").unwrap().is_none());
            assert!(tester.query_by_text("Currency code").unwrap().is_none());
            tester.tap(&Finder::text("Add account")).unwrap();
            tester.enter_text(&Finder::label("Account name"), "New").unwrap();
            tester.enter_text(&Finder::label("Currency code"), "GBP").unwrap();
            tester.tap(&Finder::aria_role(Role::Button, "Save")).unwrap();
            for _ in 0..40 { tokio::time::sleep(std::time::Duration::from_millis(10)).await; tester.pump(); if tester.query_by_text("New").unwrap().is_some() { break; } }
            tester.get_by_text("New").unwrap();
            tester.tap(&Finder::aria_role(Role::Button, "Bank")).unwrap();
            for _ in 0..40 { tokio::time::sleep(std::time::Duration::from_millis(10)).await; tester.pump(); if tester.query_by_text("Could not load transactions.").unwrap().is_some() { break; } }
            tester.get_by_text("Could not load transactions.").unwrap();
            tester.tap(&Finder::text("Retry")).unwrap();
            for _ in 0..40 { tokio::time::sleep(std::time::Duration::from_millis(10)).await; tester.pump(); if tester.query_by_text("Lunch").unwrap().is_some() { break; } }
            tester.get_by_text("Transfer to Savings").unwrap();
            tester.get_by_text("Transfer from Wallet").unwrap();
            tester.get_by_text("Market").unwrap();
            assert_eq!(tester.find_all(&Finder::text("1 Jan 2026")).len(), 4);
            assert!(tester.query_by_text("Retry").unwrap().is_none());
            assert!(tester.semantics().contains("button \"Bank\" [pressed=true]"));
            assert!(tester.query_by_text("Reload transactions").unwrap().is_none());
            assert!(tester.query_by_text("Description").unwrap().is_none());
            tester.tap(&Finder::text("Add transaction")).unwrap();
            assert!(tester.query_by_text("Add transaction").unwrap().is_none());
            tester.get_by_text("Save transaction").unwrap();
            tester.enter_text(&Finder::label("Description"), "Lunch").unwrap();
            tester.enter_text(&Finder::label("Amount"), "123").unwrap();
            assert_eq!(tester.find(&Finder::label("Amount")).unwrap().props.keyboard, Some(leptoskit::native::Keyboard::Number), "a yen amount has no decimal places");
            tester.tap(&Finder::label("Date: Choose date")).unwrap();
            tester.tap(&Finder::label("Cancel")).unwrap();
            tester.find(&Finder::label("Date: Choose date")).unwrap();
            let today = crate::services::entity_today("UTC").unwrap();
            crate::components::calendar::select_date_for_test(&mut tester, "Date", None, today);
            tester.find(&Finder::label(format!("Date: {}", calm_forms::display_date(&today.to_string())))).unwrap();
            crate::components::calendar::select_date_for_test(&mut tester, "Date", Some(today), chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
            tester.tap(&Finder::text("Load envelopes for date")).unwrap();
            tester.tap(&Finder::aria_role(Role::Button, "Envelope: Uncategorised")).unwrap();
            for _ in 0..40 { tokio::time::sleep(std::time::Duration::from_millis(10)).await; tester.pump(); if tester.query_by_text("Food").unwrap().is_some() { break; } }
            tester.tap(&Finder::text("Split into lines")).unwrap();
            tester.enter_text(&Finder::label("Line 1 amount"), "100").unwrap();
            assert_eq!(tester.find(&Finder::label("Line 1 amount")).unwrap().props.keyboard, Some(leptoskit::native::Keyboard::Number), "a yen amount has no decimal places");
            tester.tap(&Finder::text("Line 1: Food")).unwrap();
            tester.tap(&Finder::text("Add a line")).unwrap();
            tester.enter_text(&Finder::label("Line 1 amount"), "123").unwrap();
            tester.tap(&Finder::text("Save transaction")).unwrap();
            tester.get_by_text("Enter valid split amounts.").unwrap();
            assert_eq!(writes.load(Ordering::SeqCst), 0);
            tester.enter_text(&Finder::label("Line 1 amount"), "100").unwrap();
            tester.enter_text(&Finder::label("Line 2 amount"), "22").unwrap();
            tester.tap(&Finder::text("Line 2: Travel")).unwrap();
            tester.tap(&Finder::text("Save transaction")).unwrap();
            tester.get_by_text("Split amounts must equal the total").unwrap();
            assert_eq!(writes.load(Ordering::SeqCst), 0);
            tester.enter_text(&Finder::label("Line 2 amount"), "23.1").unwrap();
            tester.tap(&Finder::text("Save transaction")).unwrap();
            tester.get_by_text("Enter valid split amounts.").unwrap();
            assert_eq!(writes.load(Ordering::SeqCst), 0);
            tester.enter_text(&Finder::label("Line 2 amount"), "23").unwrap();
            tester.tap(&Finder::text("Save transaction")).unwrap();
            tester.tap(&Finder::text("Saving…")).unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            tester.pump();
            assert_eq!(writes.load(Ordering::SeqCst), 1);
            server.abort();
        }).await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn failed_account_fetch_is_not_shown_as_empty_success() {
		tokio::task::LocalSet::new().run_until(async {
			let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
			let url = format!("http://{}/", listener.local_addr().unwrap());
			drop(listener);
			let session = session::Session::new(Client::new(Environment::Dev, Some(&url)).unwrap());
			let credentials: AuthSuccess = serde_json::from_value(serde_json::json!({"authStrategy":"jwt", "token":"test", "authUserId":"user", "scopeNames":[]})).unwrap();
			session.sign_in(credentials);
			let owner = Owner::new();
			let screen = owner.with(|| { let screen = leptoskit::native::remember::ScreenState::new(); screen.provide(); screen });
			let navigation = Navigation::new(crate::routes::Route::Accounts(Accounts { entity_id: "e".into(), initial_account_id: None }));
			let mut tester = WidgetTester::new(move || owner.with(|| { session::install(Ok(session.clone())); screen.build(|| navigation.render()) }), 390.0, 3000.0).unwrap();
			for _ in 0..40 { tokio::time::sleep(std::time::Duration::from_millis(10)).await; tester.pump(); if tester.query_by_text("Could not load accounts.").unwrap().is_some() { break; } }
			tester.get_by_text("Could not load accounts.").unwrap();
			tester.get_by_text("Retry").unwrap();
			assert!(tester.query_by_text("No transactions yet").unwrap().is_none());
		}).await;
	}
}
