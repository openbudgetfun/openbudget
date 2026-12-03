//! Review one statement, post its selected rows and retain their exact IDs.

use std::collections::HashMap;
use std::collections::HashSet;

use leptoskit::native::EventOutcome;
use leptoskit::native::FocusRequest;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_serverpod_client::ImportRow;
use openbudget_serverpod_client::TransactionInput;
use openbudget_serverpod_client::TransactionLineInput;
use openbudget_serverpod_client::TransactionView;
use reactive_graph::traits::UpdateUntracked;

use super::table::Ledger;
use crate::components::balances::budget_amount;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::services::import_csv::Column;
use crate::services::import_csv::DateOrder;
use crate::services::import_csv::Preview;
use crate::services::import_csv::PreviewRow;
use crate::services::import_csv::{self};
use crate::services::tasks;
use crate::theme::*;

#[cfg(target_arch = "wasm32")]
const MAX_FILE_BYTES: u32 = 1_048_576;

#[derive(Clone)]
struct Review {
	preview: Preview,
	duplicates: HashSet<usize>,
	excluded: HashSet<usize>,
	unverified: HashSet<usize>,
	categories: HashMap<usize, String>,
	payees: HashMap<usize, ImportPayee>,
}

#[derive(Clone)]
struct ImportPayee {
	name: String,
	id: Option<String>,
}

impl Review {
	fn includes(&self, line: usize) -> bool {
		!self.excluded.contains(&line)
	}

	fn selected(&self) -> impl Iterator<Item = &PreviewRow> {
		self.preview
			.rows
			.iter()
			.filter(|row| self.includes(row.line))
	}

	fn name<'a>(&'a self, row: &'a PreviewRow) -> &'a str {
		self.payees
			.get(&row.line)
			.map_or(&row.input.description, |payee| &payee.name)
	}
}

#[derive(Clone, Default)]
struct Report {
	imported: usize,
	remaining: Vec<String>,
	skipped: usize,
	failed: Vec<usize>,
	unknown: Vec<usize>,
	remove_failed: usize,
	duplicates: usize,
	need_category: usize,
}

impl Report {
	fn summary(&self, account: &str) -> String {
		let mut copy = format!("Imported {} into {account}.", self.imported);
		if self.duplicates > 0 {
			copy.push_str(&format!(" {} already here, skipped.", self.duplicates));
		}
		if self.skipped > self.duplicates {
			copy.push_str(&format!(" {} left out.", self.skipped - self.duplicates));
		}
		if self.need_category > 0 {
			copy.push_str(&format!(" {} need a category.", self.need_category));
		}
		copy
	}
}

#[derive(Clone, Default)]
enum Phase {
	#[default]
	Source,
	Reviewing,
	Review(Review),
	Importing {
		done: usize,
		total: usize,
	},
	Result(Report),
	Removing,
}

fn review(ledger: &Ledger, preview: Preview, phase: RwSignal<Phase>, action: FocusRequest) {
	if preview.rows.len() > import_csv::MAX_ROWS {
		return;
	}
	phase.set(Phase::Reviewing);
	let ledger = ledger.clone();
	let Some(account_id) = ledger.account.id.clone() else {
		return;
	};
	tasks::spawn(async move {
		let entity = ledger.ctx.route.entity_id.clone();
		let known = ledger
			.ctx
			.session
			.request(|client, token| {
				let entity = entity.clone();
				async move { client.list_payees(&token, &entity).await }
			})
			.await
			.unwrap_or_default()
			.into_iter()
			.filter_map(|payee| Some((payee.id?, payee.name)))
			.collect::<Vec<_>>();
		let mut duplicates = HashSet::new();
		let mut unverified = HashSet::new();
		let mut seen = HashSet::new();
		let mut checks = HashMap::new();
		let mut payees = HashMap::new();
		let mut category_memory = HashMap::new();
		let mut categories = HashMap::new();
		for row in &preview.rows {
			if phase.try_get_untracked().is_none() {
				return;
			}
			let key = (row.input.date.clone(), row.input.amount_minor);
			let matched = if let Some(previous) = checks.get(&key) {
				*previous
			} else {
				let account_id = account_id.clone();
				let (day, minor) = key.clone();
				let found = ledger
					.ctx
					.session
					.request(move |client, token| {
						let (account_id, day) = (account_id.clone(), day.clone());
						async move {
							client
								.find_duplicates(&token, &account_id, &day, minor)
								.await
						}
					})
					.await
					.ok()
					.map(|rows: Vec<TransactionView>| !rows.is_empty());
				checks.insert(key, found);
				found
			};
			if matched == Some(true)
				|| !seen.insert((
					row.date,
					row.input.amount_minor,
					row.input.description.to_lowercase(),
				)) {
				duplicates.insert(row.line);
			}
			if matched.is_none() {
				unverified.insert(row.line);
			}
			let payee = clean_payee(&row.input.description, &known);
			if ledger.account.on_budget
				&& row.input.amount_minor < 0
				&& !duplicates.contains(&row.line)
				&& !unverified.contains(&row.line)
				&& let Some(id) = &payee.id
			{
				if !category_memory.contains_key(id) {
					let category = ledger
						.ctx
						.session
						.request(|client, token| {
							let (entity, id) = (entity.clone(), id.clone());
							async move { client.last_used_envelope_id(&token, &entity, &id).await }
						})
						.await
						.ok()
						.flatten();
					category_memory.insert(id.clone(), category);
				}
				if let Some(Some(category)) = category_memory.get(id) {
					categories.insert(row.line, category.clone());
				}
			}
			payees.insert(row.line, payee);
		}
		let excluded = duplicates.union(&unverified).copied().collect();
		if phase
			.try_set(Phase::Review(Review {
				preview,
				duplicates,
				excluded,
				unverified,
				categories,
				payees,
			}))
			.is_none()
		{
			action.request();
		}
	});
}

/// One reviewed row as the server's batch import receives it: the payee
/// chosen in the review, the bank's own text kept in the memo when the
/// payee reads differently, and the statement's external ID, which marks
/// the movement as imported so Books can record it.
fn import_row(review: &Review, row: &PreviewRow) -> ImportRow {
	let name = review.name(row);
	let mut input = ImportRow::new(
		row.input.date.clone(),
		row.input.amount_minor,
		name.to_owned(),
		row.input.external_id.clone(),
	);
	input.payee_name = (!name.is_empty()).then(|| name.to_owned());
	if name != row.input.description {
		input.memo = Some(format!("Bank description: {}", row.input.description));
	}
	input
}

/// The movement a sent row became: the same day, amount and description,
/// taken in order, so two identical rows pair with two transactions.
fn match_inserted<'a>(
	sent: &[(usize, ImportRow)],
	inserted: &'a [TransactionView],
) -> Vec<(usize, &'a TransactionView)> {
	let mut free: Vec<_> = inserted.iter().collect();
	sent.iter()
		.filter_map(|(line, row)| {
			let at = free.iter().position(|view| {
				let transaction = &view.transaction;
				transaction.date.get(..10) == row.date.get(..10)
					&& transaction.amount_minor == row.amount_minor
					&& transaction.description.as_deref().unwrap_or_default() == row.description
			})?;
			Some((*line, free.remove(at)))
		})
		.collect()
}

/// Every movement on the account between two days, both included.
async fn rows_between(
	ledger: &Ledger,
	account_id: &str,
	from: &str,
	to: &str,
) -> Result<Vec<TransactionView>, crate::services::session::SessionError> {
	let mut query = openbudget_serverpod_client::TransactionQuery::new(&ledger.ctx.route.entity_id);
	query.account_id = Some(account_id.to_owned());
	query.from_date = Some(from.to_owned());
	query.to_date = Some(to.to_owned());
	query.limit = 200;
	let mut rows = Vec::new();
	loop {
		let page = ledger
			.ctx
			.session
			.request(|client, token| {
				let query = query.clone();
				async move { client.list_transactions(&token, &query).await }
			})
			.await?;
		rows.extend(page.items);
		match page.next_cursor {
			Some(cursor) => query.cursor = Some(cursor),
			None => return Ok(rows),
		}
	}
}

/// Posts the selected rows as one batch, so each keeps its external ID,
/// then gives each new movement the category chosen in the review. The new
/// movements are found by comparing the account before and after, which
/// keeps their exact IDs for "Remove these".
fn import(ledger: &Ledger, review: Review, phase: RwSignal<Phase>, done: FocusRequest) {
	if !matches!(phase.get_untracked(), Phase::Review(_)) {
		return;
	}
	let count = review.selected().count();
	let Some(id) = ledger.account.id.clone() else {
		return;
	};
	if count == 0 {
		return;
	}
	let ledger = ledger.clone();
	let mut report = Report {
		skipped: review.preview.rows.len() - count,
		duplicates: review.duplicates.intersection(&review.excluded).count(),
		..Report::default()
	};
	phase.set(Phase::Importing {
		done: 0,
		total: count,
	});
	tasks::spawn(async move {
		let session = ledger.ctx.session.clone();
		let generation = session.generation();
		let sent: Vec<_> = review
			.selected()
			.map(|row| (row.line, import_row(&review, row)))
			.collect();
		let from = sent.iter().map(|(_, row)| &row.date).min().cloned();
		let to = sent.iter().map(|(_, row)| &row.date).max().cloned();
		let (Some(from), Some(to)) = (from, to) else {
			return;
		};
		let before = rows_between(&ledger, &id, &from, &to).await;
		let rows: Vec<_> = sent.iter().map(|(_, row)| row.clone()).collect();
		let result = if session.generation() == generation {
			let id = id.clone();
			session
				.request(move |client, token| {
					let (id, rows) = (id.clone(), rows.clone());
					async move { client.import_rows(&token, &id, &rows).await }
				})
				.await
		} else {
			Err(crate::services::session::SessionError::Changed)
		};
		match result {
			Ok(result) => {
				for error in &result.errors {
					if let Some((line, _)) = error
						.split_once(':')
						.and_then(|(index, _)| index.trim().parse::<usize>().ok())
						.and_then(|index| sent.get(index))
					{
						report.failed.push(*line);
					}
				}
				report.duplicates += result.skipped_duplicate_count;
				report.skipped += result.skipped_duplicate_count;
				let after = rows_between(&ledger, &id, &from, &to).await;
				match (before, after) {
					(Ok(before), Ok(after)) => {
						let known: HashSet<_> = before
							.iter()
							.filter_map(|row| row.transaction.id.clone())
							.collect();
						let inserted: Vec<_> = after
							.into_iter()
							.filter(|row| {
								row.transaction
									.id
									.as_ref()
									.is_some_and(|id| !known.contains(id))
							})
							.collect();
						let failed: HashSet<_> = report.failed.iter().copied().collect();
						let waiting: Vec<_> = sent
							.iter()
							.filter(|(line, _)| !failed.contains(line))
							.cloned()
							.collect();
						let matched = match_inserted(&waiting, &inserted);
						for (done, (line, view)) in matched.iter().enumerate() {
							let Some(transaction_id) = view.transaction.id.clone() else {
								continue;
							};
							report.imported += 1;
							report.remaining.push(transaction_id.clone());
							let needs_category = ledger.account.on_budget
								&& view.transaction.amount_minor < 0
								&& !review.categories.contains_key(line);
							report.need_category += usize::from(needs_category);
							let mut input = TransactionInput::new(
								id.clone(),
								view.transaction.date.clone(),
								view.transaction.amount_minor,
								view.transaction.description.clone().unwrap_or_default(),
								Vec::new(),
							);
							input.payee_id = view.transaction.payee_id.clone();
							input.memo = view.transaction.memo.clone();
							let mut shown = (*view).clone();
							if let Some(category) = review.categories.get(line) {
								input.lines = vec![TransactionLineInput::new(
									view.transaction.amount_minor,
									Some(category.clone()),
								)];
								let saved = session
									.request(|client, token| {
										let (transaction_id, input) =
											(transaction_id.clone(), input.clone());
										async move {
											client
												.update_transaction(&token, &transaction_id, &input)
												.await
										}
									})
									.await;
								match saved {
									Ok(saved) => shown = saved,
									Err(_) => report.need_category += 1,
								}
							}
							// The register shows each new row at once, as a
							// row added by hand appears.
							ledger.apply(&super::changes::Mutation::Create(input), vec![shown]);
							let _ = phase.try_set(Phase::Importing {
								done: done + 1,
								total: count,
							});
						}
						let paired: HashSet<_> = matched.iter().map(|(line, _)| *line).collect();
						let unexplained = result.inserted_count.saturating_sub(matched.len());
						if unexplained > 0 {
							report.unknown.extend(
								waiting
									.iter()
									.map(|(line, _)| *line)
									.filter(|line| !paired.contains(line))
									.take(unexplained),
							);
						}
					}
					_ => {
						report.imported = result.inserted_count;
						report.unknown.extend(
							sent.iter()
								.map(|(line, _)| *line)
								.filter(|line| !report.failed.contains(line)),
						);
					}
				}
			}
			Err(crate::services::session::SessionError::Request(
				openbudget_serverpod_client::Error::Server {
					status: 400 | 403 | 404 | 409 | 422,
					..
				},
			)) => report.failed.extend(sent.iter().map(|(line, _)| *line)),
			Err(_) => report.unknown.extend(sent.iter().map(|(line, _)| *line)),
		}
		let name = &ledger.account.name;
		ledger
			.ctx
			.memory
			.update(|state| state.announce(report.summary(name)));
		ledger.refresh_filter();
		ledger.refresh_balances();
		if phase.try_set(Phase::Result(report)).is_none() {
			done.request();
		}
	});
}

fn remove(ledger: &Ledger, mut report: Report, phase: RwSignal<Phase>) {
	if !matches!(phase.get_untracked(), Phase::Result(_)) {
		return;
	}
	phase.set(Phase::Removing);
	let ledger = ledger.clone();
	tasks::spawn(async move {
		let mut remaining = Vec::new();
		for id in &report.remaining {
			let target = id.clone();
			let result = ledger
				.ctx
				.session
				.request(move |client, token| {
					let id = target.clone();
					async move { client.delete_transaction(&token, &id).await }
				})
				.await;
			if !matches!(
				result,
				Ok(())
					| Err(crate::services::session::SessionError::Request(
						openbudget_serverpod_client::Error::Server { status: 404, .. }
					))
			) {
				remaining.push(id.clone());
			}
		}
		let removed = report.remaining.len() - remaining.len();
		report.remove_failed = remaining.len();
		report.remaining = remaining;
		ledger.ctx.memory.update(|state| {
			state.announce(if report.remove_failed == 0 {
				format!("Removed {removed} imported transactions.")
			} else {
				format!(
					"Removed {removed}. Could not confirm removal of {}.",
					report.remove_failed
				)
			});
		});
		ledger.load(false);
		ledger.refresh_balances();
		let _ = phase.try_set(Phase::Result(report));
	});
}

pub(super) fn sheet(ledger: &Ledger) -> Element {
	let key = (ledger.ctx.session.generation(), &ledger.account.id);
	let csv = remember_keyed(&key, || {
		ledger
			.ctx
			.memory
			.with_untracked(|state| state.dropped_csv.clone().unwrap_or_default())
	});
	ledger
		.ctx
		.memory
		.update_untracked(|state| state.dropped_csv = None);
	let columns = remember_keyed(&key, Vec::<Column>::new);
	let order = remember_keyed(&key, DateOrder::default);
	let selecting_column = remember_keyed(&key, || None::<usize>);
	let selecting_category = remember_keyed(&key, || None::<usize>);
	let category_search = remember_keyed(&key, String::new);
	let category_focus = FocusRequest::new();
	let review_focus = FocusRequest::new();
	let done_focus = FocusRequest::new();
	let choosing_account = remember_keyed(&key, || false);
	let phase = remember_keyed(&key, Phase::default);
	let error = remember_keyed(&key, || {
		ledger
			.ctx
			.memory
			.with_untracked(|state| state.drop_error.clone().unwrap_or_default())
	});
	let close = ledger.ctx.clone();
	let close_button = close.clone();
	let current = phase.get();
	let entering_csv = matches!(current, Phase::Source);
	let working = matches!(
		current,
		Phase::Reviewing | Phase::Importing { .. } | Phase::Removing
	);
	let mut body = View().class("gap-3").child(
		View()
			.class("flex-row items-center justify-between")
			.child(
				calm::title(if matches!(current, Phase::Review(_)) {
					"Review the import"
				} else {
					"Import transactions"
				})
				.class("min-w-0 flex-1 text-2xl!"),
			)
			.child(
				ledger_layout::icon_button("Close import", Icon::Close)
					.unavailable(working.then_some("Wait for the import to finish."))
					.on_press(move || close_button.close_sheet()),
			),
	);
	let accounts = match ledger.ctx.accounts.state() {
		crate::services::budget_accounts::AccountsState::Ready(accounts) => accounts,
		_ => Vec::new(),
	};
	let available = accounts.iter().filter(|account| {
		crate::services::register::is_writable(account, &ledger.ctx.route.entity_id)
	});
	let account_label = format!("{} · {}", ledger.account.name, ledger.account.currency_code);
	if matches!(current, Phase::Source) && available.clone().count() > 1 {
		body = body.child(
			calm_forms::picker_row("Target account", &account_label)
				.aria_expanded(choosing_account.get())
				.on_press(move || choosing_account.update(|open| *open = !*open)),
		);
		if choosing_account.get() {
			let choices = available.filter_map(|account| {
				let id = account.id.clone()?;
				let close = close.clone();
				let selected = ledger.account.id.as_ref() == Some(&id);
				Some(
					calm_forms::choice_detail(&account.name, &account.currency_code, selected)
						.on_press(move || {
							choosing_account.set(false);
							if !selected {
								close
									.memory
									.update(|state| state.dropped_csv = Some(csv.get_untracked()));
								close.navigation.replace(crate::routes::Accounts {
									initial_account_id: Some(id.clone()),
									txn: None,
									..close.route.clone()
								});
							}
						}),
				)
			});
			body = body.child(calm_forms::choice_group("Target account", choices));
		}
	} else {
		body = body.child(Text(format!("Into {account_label}")).class("text-sm"));
	}
	match current {
		Phase::Source => {
			#[cfg(target_arch = "wasm32")]
			{
				body = body.child(calm::action("Choose a CSV file").on_press(move || {
					pick_file(csv, columns, error);
				}));
			}
			let source = csv.get();
			body = body.child(
				TextArea()
					.id("register-csv-source")
					.aria_label("Paste CSV")
					.placeholder("Paste a bank CSV")
					.value(source.clone())
					.class("min-h-24 rounded-md border p-2 text-sm")
					.class(tone_class("border", CONTROL))
					.on_change(move |value| {
						csv.set(value.to_owned());
						columns.set(Vec::new());
						error.set(String::new());
						selecting_column.set(None);
					}),
			);
			if let Some(detected) = import_csv::detected_columns(&source) {
				let overrides = columns.get();
				let active = selecting_column.get();
				let mut controls = View().class("gap-1");
				for (index, (name, detected_role)) in detected.iter().enumerate() {
					let role = overrides.get(index).copied().unwrap_or(*detected_role);
					let label = format!("{name}: {}", role.label());
					controls = controls.child(
						calm_forms::picker_row(name, role.label())
							.aria_label(label)
							.on_press(move || {
								selecting_column.set(if active == Some(index) {
									None
								} else {
									Some(index)
								});
							}),
					);
					if active == Some(index) {
						let detected = detected.clone();
						controls = controls.child(calm_forms::choice_group(
							"Map column to",
							Column::ALL.map(|choice| {
								let defaults = detected.clone();
								calm_forms::choice(choice.label(), role == choice).on_press(
									move || {
										columns.update(|columns| {
											if columns.is_empty() {
												columns
													.extend(defaults.iter().map(|(_, role)| *role));
											}
											if !matches!(choice, Column::Ignore | Column::Balance) {
												for column in columns
													.iter_mut()
													.filter(|column| **column == choice)
												{
													*column = Column::Ignore;
												}
											}
											columns[index] = choice;
										});
										selecting_column.set(None);
									},
								)
							}),
						));
					}
				}
				body = body.child(controls).child(calm_forms::choice_group(
					"Date format",
					DateOrder::ALL.map(|choice| {
						calm_forms::choice(choice.label(), choice == order.get())
							.on_press(move || order.set(choice))
					}),
				));
			}
			let currency = openbudget_money::currency_for_code(&ledger.account.currency_code);
			let flow = ledger.clone();
			let reason = if source.trim().is_empty() {
				Some("Choose a CSV file or paste its contents.".into())
			} else if currency.is_none() {
				Some("This account currency is unavailable.".into())
			} else {
				None
			};
			let start_review = std::sync::Arc::new(move || {
				if source.trim().is_empty() {
					return;
				}
				if let Some(currency) = &currency {
					let selected = columns.get_untracked();
					let date_order = order.get_untracked();
					let preview = if selected.is_empty() && date_order == DateOrder::Auto {
						import_csv::parse(&source, currency)
					} else {
						import_csv::parse_with(&source, currency, &selected, date_order)
					};
					if preview.rows.len() > import_csv::MAX_ROWS {
						error.set(format!(
							"Review up to {} rows at a time.",
							import_csv::MAX_ROWS
						));
					} else {
						review(&flow, preview, phase, review_focus);
					}
				}
			});
			body = body
				.child(calm::primary_with_reason(
					SketchPrimary("Review import")
						.enabled(reason.is_none())
						.on_press({
							let start = start_review.clone();
							move || start()
						}),
					reason,
				))
				.on_key(move |key| {
					if key.key == "Enter" && (key.ctrl || key.meta) {
						start_review();
						EventOutcome::Handled
					} else {
						EventOutcome::Unhandled
					}
				});
		}
		Phase::Reviewing => body = body.child(super::pencil("Checking for duplicates", 4)),
		Phase::Review(review) => {
			let count = review.selected().count();
			let duplicates = review.duplicates.len();
			let need = review
				.selected()
				.filter(|row| {
					row.input.amount_minor < 0 && !review.categories.contains_key(&row.line)
				})
				.count();
			body = body
				.child(
					Text(format!(
						"{count} to add · {duplicates} already here · {need} need a category (you can do it later)"
					))
					.class("text-sm"),
				)
				.child(preview_table(
					ledger,
					&review,
					phase,
					selecting_category,
					category_search,
					category_focus,
				))
				.children(
					review
						.preview
						.errors
						.iter()
						.cloned()
						.map(|message| Text(message).class("text-sm")),
				)
				.child(
					calm::action("Change file or columns")
						.on_press(move || phase.set(Phase::Source)),
				);
			let flow = ledger.clone();
			let submit =
				std::sync::Arc::new(move || import(&flow, review.clone(), phase, done_focus));
			body = body
				.child(calm::primary_with_reason(
					SketchPrimary(format!("Import {count}"))
						.focus_on(review_focus)
						.enabled(count > 0)
						.on_press({
							let submit = submit.clone();
							move || submit()
						}),
					(count == 0).then(|| "Include a transaction first.".into()),
				))
				.on_key(move |key| {
					if key.key == "Enter" && (key.meta || key.ctrl) {
						submit();
						EventOutcome::Handled
					} else {
						EventOutcome::Unhandled
					}
				});
		}
		Phase::Importing { done, total } => {
			body = body.child(Text(format!("Importing {done} of {total}…")).role(Role::Status))
		}
		Phase::Removing => {
			body = body.child(Text("Removing imported transactions…").role(Role::Status))
		}
		Phase::Result(report) => {
			let flow = ledger.clone();
			let finish = ledger.clone();
			let done = close.clone();
			let imported = report.remaining.clone();
			body = body
				.child(Heading(2, "Import results").class(DISPLAY).class("text-lg"))
				.child(Text(report.summary(&ledger.account.name)).role(Role::Status))
				.children(
					(!report.failed.is_empty())
						.then(|| Text(format!("Could not save rows {}.", lines(&report.failed)))),
				)
				.children((!report.unknown.is_empty()).then(|| {
					Text(format!(
						"Could not confirm rows {}. Check the register before importing them again.",
						lines(&report.unknown)
					))
				}))
				.children((report.remove_failed > 0).then(|| {
					Text(format!(
						"Could not confirm removal of {} transactions.",
						report.remove_failed
					))
				}))
				.children((!report.remaining.is_empty()).then(|| {
					calm::action(format!(
						"Remove these {} transactions",
						report.remaining.len()
					))
					.on_press(move || remove(&flow, report.clone(), phase))
				}))
				.child(
					SketchPrimary("Done")
						.focus_on(done_focus)
						.on_press(move || {
							finish.replace_checked(imported.clone());
							crate::navigation::return_to(
								&done.navigation,
								crate::routes::Accounts {
									f: None,
									q: None,
									txn: None,
									sheet: None,
									..done.route.clone()
								},
							);
						}),
				);
		}
	}
	if !error.get().is_empty() {
		body = body.child(Text(error.get()).role(Role::Alert));
	}
	let sheet = ledger_layout::sheet(
		"Import transactions",
		"register-import-sheet",
		ledger_layout::Form::Full,
		ledger_layout::Parts::titled(body),
		move || {
			if !working {
				close.close_sheet();
			}
		},
	);
	if entering_csv {
		sheet.initial_focus("register-csv-source")
	} else {
		sheet
	}
}

fn lines(rows: &[usize]) -> String {
	rows.iter()
		.map(usize::to_string)
		.collect::<Vec<_>>()
		.join(", ")
}

fn clean_payee(raw: &str, known: &[(String, String)]) -> ImportPayee {
	let tidy = raw.split_whitespace().collect::<Vec<_>>().join(" ");
	let base = tidy.rsplit_once(' ').and_then(|(name, suffix)| {
		(suffix.len() >= 3 && suffix.bytes().all(|byte| byte.is_ascii_digit())).then_some(name)
	});
	let prior = |candidate: &str| {
		let lower = candidate.to_lowercase();
		known.iter().find(|(_, name)| name.to_lowercase() == lower)
	};
	if let Some((id, name)) = prior(&tidy).or_else(|| base.and_then(prior)) {
		return ImportPayee {
			name: name.clone(),
			id: Some(id.clone()),
		};
	}
	let name = if tidy.chars().any(char::is_uppercase) && !tidy.chars().any(char::is_lowercase) {
		base.unwrap_or(&tidy)
			.split_whitespace()
			.map(|word| {
				let mut letters = word.chars();
				let first = letters.next().into_iter().flat_map(char::to_uppercase);
				first
					.chain(letters.flat_map(char::to_lowercase))
					.collect::<String>()
			})
			.collect::<Vec<_>>()
			.join(" ")
	} else {
		tidy
	};
	ImportPayee { name, id: None }
}

fn preview_table(
	ledger: &Ledger,
	review: &Review,
	phase: RwSignal<Phase>,
	selecting: RwSignal<Option<usize>>,
	search: RwSignal<String>,
	focus: FocusRequest,
) -> Element {
	View()
		.role(Role::Table)
		.aria_label("CSV preview")
		.children(review.preview.rows.iter().map(|row| {
			let line = row.line;
			let money = budget_amount(row.input.amount_minor, &ledger.account.currency_code);
			let date = row.date.format("%-d %b").to_string();
			let name = review.name(row).to_owned();
			let raw = (name != row.input.description).then(|| row.input.description.clone());
			let key = name.trim().to_lowercase();
			let category = review.categories.get(&line);
			let category_name = category
				.and_then(|id| ledger.category(id))
				.unwrap_or_else(|| "Uncategorised".into());
			let same_payee = review
				.preview
				.rows
				.iter()
				.filter(|other| {
					other.input.amount_minor < 0 && review.name(other).trim().to_lowercase() == key
				})
				.map(|row| row.line)
				.collect::<Vec<_>>();
			let choosing = selecting.get() == Some(line);
			let duplicate = review
				.duplicates
				.contains(&line)
				.then(|| format!("Already here: {date}, {money}"));
			let warning = duplicate.or_else(|| {
				review
					.unverified
					.contains(&line)
					.then(|| "Could not check for duplicates. Your CSV is kept.".into())
			});
			let cells =
				View()
					.role(Role::Row)
					.class("min-h-11 flex-row items-center gap-2")
					.child(
						Checkbox(review.includes(line))
							.aria_label(format!("Include {name}, {date}, {money}"))
							.on_toggle(move |included| {
								phase.update(|state| {
									if let Phase::Review(review) = state {
										if included {
											review.excluded.remove(&line);
										} else {
											review.excluded.insert(line);
										}
									}
								})
							}),
					)
					.child(Text(date.clone()).class("text-xs"))
					.child(
						View()
							.class("min-w-0 flex-1 gap-1")
							.child(Text(name.clone()).class("text-sm"))
							.children(raw.map(|raw| {
								Text(raw).class("text-xs").class(tone_class("text", INK_3))
							}))
							.children(warning.map(|warning| {
								Text(warning)
									.class("text-xs")
									.class(tone_class("text", INK_3))
							})),
					)
					.child(Text(money).class(FIGURES).class("text-sm"));
			View()
				.class("relative gap-1 pb-2")
				.child(calm::row_rule(calm::Rule::Light))
				.child(cells)
				.children(
					(row.input.amount_minor < 0 && ledger.account.on_budget).then(|| {
						View()
							.class("gap-1 pl-6")
							.child(
								calm_forms::picker_row("Category", &category_name)
									.aria_label(format!(
										"Category for {name}, {date}: {category_name}"
									))
									.aria_expanded(choosing)
									.on_press(move || {
										search.set(String::new());
										selecting.set((!choosing).then_some(line));
										if !choosing {
											focus.request();
										}
									}),
							)
							.children(choosing.then(|| {
								super::categorise::picker(ledger, search, focus, move |id, _| {
									phase.update(|phase| {
										if let Phase::Review(review) = phase {
											review.categories.insert(line, id);
										}
									});
									selecting.set(None);
								})
							}))
							.children(category.cloned().filter(|_| same_payee.len() > 1).map(
								|category| {
									calm::action("Apply to all rows with this payee")
										.aria_label(format!("Apply to all rows with payee {name}"))
										.on_press(move || {
											phase.update(|phase| {
												if let Phase::Review(review) = phase {
													for row in &same_payee {
														review
															.categories
															.insert(*row, category.clone());
													}
												}
											})
										})
								},
							))
					}),
				)
		}))
}

#[cfg(target_arch = "wasm32")]
fn pick_file(csv: RwSignal<String>, columns: RwSignal<Vec<Column>>, error: RwSignal<String>) {
	use leptoskit_plugin_document_picker::Options;
	use leptoskit_plugin_document_picker::{self as picker};
	let options = Options::new(MAX_FILE_BYTES).expect("valid CSV size limit");
	tasks::spawn(async move {
		#[cfg(feature = "web")]
		let selected = picker::web::pick(options).await;
		#[cfg(all(feature = "native", not(feature = "web")))]
		let selected = picker::pick(options).await;
		match selected {
			Ok(document) => {
				match file_text(&document.name, &document.bytes) {
					Ok(text) => {
						let _ = csv.try_set(text);
						let _ = columns.try_set(Vec::new());
						let _ = error.try_set(String::new());
					}
					Err(message) => {
						let _ = error.try_set(message);
					}
				}
			}
			Err(leptoskit_bridge::Error::Cancelled) => {}
			Err(_) => {
				let _ = error.try_set(
					"Could not open the CSV file. Any pasted text is kept. Choose a file up to 1 MB, or paste its contents."
						.into(),
				);
			}
		}
	});
}

#[cfg(target_arch = "wasm32")]
fn file_text(name: &str, bytes: &[u8]) -> Result<String, String> {
	if !name.to_ascii_lowercase().ends_with(".csv") {
		return Err(format!(
			"“{name}” isn't a CSV file. Export a CSV from your bank and choose that."
		));
	}
	let text =
		std::str::from_utf8(bytes).map_err(|_| "Choose a CSV file saved as UTF-8.".to_owned())?;
	Ok(text.to_owned())
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(super) fn drop_target(ledger: &Ledger) -> Option<Element> {
	browser_drop::target(ledger)
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod browser_drop {
	use std::cell::OnceCell;
	use std::cell::RefCell;

	use leptos::leptos_dom::helpers::WindowListenerHandle;
	use leptos::leptos_dom::helpers::window_event_listener_untyped;
	use wasm_bindgen::JsCast;

	use super::*;
	use crate::routes::Accounts;
	use crate::routes::Route;

	#[derive(Clone)]
	struct Target {
		ctx: super::super::Context,
		account: Option<String>,
		active: RwSignal<bool>,
	}

	thread_local! {
		static CURRENT: RefCell<Option<Target>> = const { RefCell::new(None) };
		static LISTENERS: OnceCell<[WindowListenerHandle; 3]> = const { OnceCell::new() };
	}

	pub(super) fn target(ledger: &Ledger) -> Option<Element> {
		let key = (
			ledger.ctx.session.generation(),
			&ledger.ctx.route.entity_id,
			&ledger.account.id,
		);
		let active = remember_keyed(&key, || false);
		CURRENT.replace(Some(Target {
			ctx: ledger.ctx.clone(),
			account: ledger.account.id.clone(),
			active,
		}));
		// These listeners belong to the browser, whose register view can
		// rebuild while a file is over it.
		LISTENERS.with(|listeners| {
			listeners.get_or_init(|| {
				[
					window_event_listener_untyped("dragover", drag_over),
					window_event_listener_untyped("dragleave", |_| {
						if let Some(target) = CURRENT.with_borrow(Clone::clone) {
							let _ = target.active.try_set(false);
						}
					}),
					window_event_listener_untyped("drop", drop_file),
				]
			});
		});
		active.get().then(|| {
			View()
				.class("px-4 py-2")
				.class(tone_class("bg", SELECT))
				.child(
					Text(format!("Drop to import into {}", ledger.account.name))
						.class("text-sm font-bold"),
				)
		})
	}

	fn active_register(event: &web_sys::DragEvent) -> Option<(Target, Accounts)> {
		let element = event.target()?.dyn_into::<web_sys::Element>().ok()?;
		element
			.closest("[data-testid=account-register]")
			.ok()
			.flatten()?;
		let target = CURRENT.with_borrow(Clone::clone)?;
		let Route::Accounts(route) = target.ctx.navigation.current() else {
			return None;
		};
		(route.sheet.is_none()
			&& route.entity_id == target.ctx.route.entity_id
			&& route.initial_account_id == target.account)
			.then_some((target, route))
	}

	fn drag_over(event: web_sys::Event) {
		let Some(drag) = event.dyn_ref::<web_sys::DragEvent>() else {
			return;
		};
		let Some((target, _)) = active_register(drag) else {
			return;
		};
		let has_files = drag.data_transfer().is_some_and(|data| {
			data.types()
				.iter()
				.any(|kind| kind.as_string().as_deref() == Some("Files"))
		});
		if has_files {
			event.prevent_default();
			if target.active.try_get_untracked() == Some(false) {
				target.active.set(true);
			}
		}
	}

	fn drop_file(event: web_sys::Event) {
		let Some(drag) = event.dyn_ref::<web_sys::DragEvent>() else {
			return;
		};
		let Some((target, origin)) = active_register(drag) else {
			return;
		};
		let Some(file) = drag
			.data_transfer()
			.and_then(|data| data.files())
			.and_then(|files| files.get(0))
		else {
			return;
		};
		event.prevent_default();
		let _ = target.active.try_set(false);
		tasks::spawn(async move {
			use leptoskit_plugin_document_picker::Options;
			use leptoskit_plugin_document_picker::web::read_file;
			let options = Options::new(MAX_FILE_BYTES).expect("valid CSV size limit");
			let result = if !file.name().to_ascii_lowercase().ends_with(".csv") {
				Err(format!(
					"“{}” isn't a CSV file. Export a CSV from your bank and drop that.",
					file.name()
				))
			} else {
				match read_file(&file, options).await {
					Ok(file) => file_text(&file.name, &file.bytes),
					Err(_) => Err("Could not open the CSV file. Any pasted text is kept. Choose a file up to 1 MB, or paste its contents.".into()),
				}
			};
			if target.ctx.navigation.current() != origin.clone().into() {
				return;
			}
			target.ctx.memory.update(|state| {
				match result {
					Ok(text) => {
						state.dropped_csv = Some(text);
						state.drop_error = None;
					}
					Err(error) => {
						state.dropped_csv = None;
						state.drop_error = Some(error);
					}
				}
			});
			target.ctx.navigation.navigate(origin.with_sheet("import"));
		});
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_statement_reference_does_not_duplicate_a_known_payee() {
		let known = [("corner".to_owned(), "Corner Fresh".to_owned())];
		let match_ = clean_payee("CORNER FRESH 0442", &known);
		assert_eq!(match_.name, "Corner Fresh");
		assert_eq!(match_.id.as_deref(), Some("corner"));
		assert_eq!(clean_payee("Station 5", &known).name, "Station 5");
	}

	fn view(id: &str, date: &str, amount: i64, description: &str) -> TransactionView {
		serde_json::from_value(serde_json::json!({
			"transaction": {
				"id": id, "accountId": "everyday", "date": date, "amountMinor": amount,
				"description": description, "revision": 0
			},
			"accountCurrencyCode": "GBP", "accountName": "Everyday", "lines": []
		}))
		.unwrap()
	}

	#[test]
	fn a_reviewed_row_keeps_its_external_id_payee_and_bank_text() {
		let preview = import_csv::parse(
			"Date,Description,Amount,External ID\n2026-03-03,CORNER FRESH 0442,-46.18,FX-1\n2026-03-04,Salary,1200,",
			openbudget_money::currency_for_code("GBP").unwrap(),
		);
		let review = Review {
			payees: HashMap::from([(
				2,
				ImportPayee {
					name: "Corner Fresh".into(),
					id: Some("corner".into()),
				},
			)]),
			duplicates: HashSet::new(),
			excluded: HashSet::new(),
			unverified: HashSet::new(),
			categories: HashMap::new(),
			preview,
		};
		let rows: Vec<_> = review
			.selected()
			.map(|row| import_row(&review, row))
			.collect();
		assert_eq!(rows[0].external_id.as_deref(), Some("FX-1"));
		assert_eq!(rows[0].description, "Corner Fresh");
		assert_eq!(rows[0].payee_name.as_deref(), Some("Corner Fresh"));
		assert_eq!(
			rows[0].memo.as_deref(),
			Some("Bank description: CORNER FRESH 0442")
		);
		assert_eq!(rows[0].amount_minor, -4618);
		// Without an ID column the server derives one, which still marks the
		// movement as imported.
		assert_eq!(rows[1].external_id, None);
		assert_eq!(rows[1].memo, None);
	}

	#[test]
	fn inserted_movements_pair_with_their_reviewed_lines_in_order() {
		let row = |date: &str, amount, description: &str| {
			ImportRow::new(
				format!("{date}T00:00:00.000Z"),
				amount,
				description.into(),
				None,
			)
		};
		let sent = [
			(2, row("2026-03-03", -500, "Coffee")),
			(3, row("2026-03-03", -500, "Coffee")),
			(4, row("2026-03-04", 1200, "Salary")),
			(5, row("2026-03-05", -99, "Already here")),
		];
		let inserted = [
			view("b", "2026-03-04T00:00:00.000Z", 1200, "Salary"),
			view("c", "2026-03-03T00:00:00.000Z", -500, "Coffee"),
			view("d", "2026-03-03T00:00:00.000Z", -500, "Coffee"),
			view("z", "2026-03-05T00:00:00.000Z", -99, "Someone else's"),
		];
		let pairs: Vec<_> = match_inserted(&sent, &inserted)
			.into_iter()
			.map(|(line, view)| (line, view.transaction.id.clone().unwrap()))
			.collect();
		assert_eq!(pairs, [(2, "c".into()), (3, "d".into()), (4, "b".into())]);
	}

	#[test]
	fn included_rows_keep_csv_line_identity_and_order() {
		let preview = import_csv::parse(
			"Date,Description,Amount\n2026-12-01,A,-2\nbad,skip,4\n2026-12-02,B,-3\n2026-12-02,C,-4",
			openbudget_money::currency_for_code("GBP").unwrap(),
		);
		let mut review = Review {
			preview,
			duplicates: HashSet::from([4]),
			excluded: HashSet::from([4, 5]),
			unverified: HashSet::new(),
			categories: HashMap::new(),
			payees: HashMap::new(),
		};
		assert_eq!(
			review.selected().map(|row| row.line).collect::<Vec<_>>(),
			[2]
		);
		review.excluded.remove(&5);
		assert_eq!(
			review.selected().map(|row| row.line).collect::<Vec<_>>(),
			[2, 5]
		);
		assert!(review.duplicates.contains(&4));
	}
}
