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
use crate::components::intake;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::routes::Route;
use crate::services::import_csv::Column;
use crate::services::import_csv::DateOrder;
use crate::services::import_csv::Preview;
use crate::services::import_csv::PreviewRow;
use crate::services::import_csv::{self};
use crate::services::tasks;
use crate::theme::*;

#[cfg(target_arch = "wasm32")]
const MAX_FILE_BYTES: u32 = import_csv::MAX_CSV_BYTES;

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

fn review(ledger: &Ledger, preview: Preview, phase: RwSignal<Phase>) {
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
		let _ = phase.try_set(Phase::Review(Review {
			preview,
			duplicates,
			excluded,
			unverified,
			categories,
			payees,
		}));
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
	// A CSV handed over by the file door, or kept while the target account
	// changes, replaces whatever the sheet held for this account.
	let (handed, review_now) = ledger
		.ctx
		.memory
		.with_untracked(|state| (state.dropped_csv.clone(), state.review_dropped));
	if handed.is_some() {
		ledger.ctx.memory.update_untracked(|state| {
			state.dropped_csv = None;
			state.review_dropped = false;
		});
	}
	let csv = remember_keyed(&key, String::new);
	let columns = remember_keyed(&key, Vec::<Column>::new);
	let order = remember_keyed(&key, DateOrder::default);
	let selecting_column = remember_keyed(&key, || None::<usize>);
	let selecting_category = remember_keyed(&key, || None::<usize>);
	let category_search = remember_keyed(&key, String::new);
	let category_focus = FocusRequest::new();
	let done_focus = FocusRequest::new();
	let choosing_account = remember_keyed(&key, || false);
	let phase = remember_keyed(&key, Phase::default);
	let error = remember_keyed(&key, String::new);
	if let Some(text) = handed {
		csv.update_untracked(|csv| *csv = text);
		columns.update_untracked(Vec::clear);
		phase.update_untracked(|phase| *phase = Phase::Source);
		error.update_untracked(String::clear);
	}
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
				calm::sheet_title(if matches!(current, Phase::Review(_)) {
					"Review the import"
				} else {
					"Import transactions"
				})
				.class("min-w-0 flex-1"),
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
	} else if !matches!(current, Phase::Review(_)) {
		body = body.child(Text(format!("Into {account_label}")).class("text-sm"));
	}
	let mut footer = None;
	let mut shortcut: Option<std::sync::Arc<dyn Fn() + Send + Sync>> = None;
	match current {
		Phase::Source => {
			// While the sheet is asking for a CSV, one dropped or pasted on
			// the window comes straight here instead of through the door.
			let waiting = ledger.ctx.clone();
			let taking = ledger.ctx.clone();
			intake::wait_for_statement(
				format!("Drop to import into {}", ledger.account.name),
				move || {
					waiting.navigation.current() == Route::Accounts(waiting.route.clone())
						&& phase.try_with_untracked(|phase| matches!(phase, Phase::Source))
							== Some(true)
				},
				move |statement| {
					taking.memory.update_untracked(|state| {
						state.dropped_csv = Some(statement.csv.to_string());
						state.review_dropped = true;
					});
					let _ = csv.try_set(statement.csv.to_string());
				},
			);
			#[cfg(target_arch = "wasm32")]
			{
				body = body.child(crate::components::sketch::sticker(
					crate::theme::SKY,
					91,
					View()
						.class("flex-row items-center gap-4 px-4 py-4")
						.child(
							View()
								.aria_hidden(true)
								.class("size-12 shrink-0 items-center justify-center rounded-xl border-2")
								.class(tone_class("border", crate::theme::SKY.pen))
								.class(tone_class("bg", crate::theme::PAPER))
								.child(Icon::Import.draw("size-7", crate::theme::SKY.pen)),
						)
						.child(
							View()
								.class("min-w-0 flex-1 items-start gap-1")
								.child(calm::action("Choose a CSV file").on_press(move || {
									pick_file(csv, columns, error);
								}))
								.child(
									Text(if crate::navigation::table_width() {
										"Or drop it anywhere on this sheet."
									} else {
										"Most banks export CSV from their statements page."
									})
										.class("text-sm")
										.class(tone_class("text", crate::theme::INK_2)),
								),
						),
				));
			}
			let source = csv.get();
			body = body.child(crate::components::sketch::sketch_editor(
				TextArea()
					.id("register-csv-source")
					.aria_label("Paste CSV")
					.placeholder("Or paste a bank CSV here")
					.value(source.clone())
					.class("min-h-24! text-sm!")
					.on_change(move |value| {
						csv.set(value.to_owned());
						columns.set(Vec::new());
						error.set(String::new());
						selecting_column.set(None);
					}),
				23,
			));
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
			let has_source = !source.trim().is_empty();
			let reason = if !has_source {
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
						review(&flow, preview, phase);
					}
				}
			});
			// A CSV the file door recognised goes straight to its review, as
			// pressing Review import would.
			if review_now && reason.is_none() {
				let start = start_review.clone();
				tasks::spawn(async move { start() });
			}
			let button = SketchPrimary("Review import").on_press({
				let start = start_review.clone();
				move || start()
			});
			footer = Some(
				View()
					.class("gap-2")
					.children(
						(!error.get().is_empty()).then(|| Text(error.get()).role(Role::Alert)),
					)
					.child(calm::primary_with_reason(button, reason)),
			);
			shortcut = Some(start_review);
		}
		Phase::Reviewing => body = body.child(super::pencil("Checking for duplicates", 4)),
		Phase::Review(review) => {
			let count = review.selected().count();
			let total = review.preview.rows.len();
			let duplicates = review.duplicates.len();
			let need = review
				.selected()
				.filter(|row| {
					row.input.amount_minor < 0 && !review.categories.contains_key(&row.line)
				})
				.count();
			body = body
				.child(crate::components::sketch::sticker(
					SKY,
					93,
					View()
						.class("gap-1 px-3 py-2")
						.child(
							View()
								.class("flex-row flex-wrap items-center justify-between gap-x-2")
								.child(calm::arrives(
									Heading(2, format!("{count} of {total} selected"))
										.class(DISPLAY)
										.class("text-xl"),
								))
								.children((duplicates > 0).then(|| {
									Text(format!("{duplicates} already here")).class("text-sm")
								})),
						)
						.children((need > 0).then(|| {
							Text(format!("{need} to categorise now or later"))
								.class("text-sm")
								.class(tone_class("text", INK_2))
						})),
				))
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
			let button = SketchPrimary(format!("Import {count}")).on_press({
				let submit = submit.clone();
				move || submit()
			});
			footer = Some(
				View()
					.class("gap-2")
					.child(
						Text(format!("Into {account_label}"))
							.class("text-center text-sm font-semibold"),
					)
					.child(calm::primary_with_reason(
						button,
						(count == 0).then(|| "Include a transaction first.".into()),
					)),
			);
			shortcut = Some(submit);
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
				}));
			footer = Some(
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
	let mut parts = ledger_layout::Parts::titled(body);
	if let Some(footer) = footer {
		parts = parts.footer(footer);
	}
	let sheet = ledger_layout::sheet(
		"Import transactions",
		"register-import-sheet",
		ledger_layout::Form::Full,
		parts,
		move || {
			if !working {
				close.close_sheet();
			}
		},
	)
	.on_key(move |key| {
		if key.key == "Enter"
			&& (key.meta || key.ctrl)
			&& let Some(run) = &shortcut
		{
			run();
			EventOutcome::Handled
		} else {
			EventOutcome::Unhandled
		}
	});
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
			let ink = if row.input.amount_minor > 0 {
				FUNDED_PEN
			} else {
				INK
			};
			let date = row.date.format("%-d %b").to_string();
			let name = review.name(row).to_owned();
			let raw = (name != row.input.description).then(|| row.input.description.clone());
			let choosing = selecting.get() == Some(line);
			let included = review.includes(line);
			let duplicate = review.duplicates.contains(&line);
			let skipped = duplicate && !included;
			let warning = if skipped {
				Some(format!("Already here: {date}, {money}"))
			} else if duplicate {
				Some("Already here".into())
			} else {
				review
					.unverified
					.contains(&line)
					.then(|| "Could not check for duplicates. Your CSV is kept.".into())
			};
			let cells = View()
				.role(Role::Row)
				.class("min-h-11 flex-row items-start gap-2 pt-2")
				.child(
					Checkbox(included)
						.aria_label(format!("Include {name}, {date}, {money}"))
						.on_toggle(move |included| {
							if !included && duplicate && choosing {
								selecting.set(None);
							}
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
				.child(
					View()
						.class("min-w-0 flex-1 gap-1")
						.child(
							Text(name.clone())
								.class("text-base font-semibold")
								.class(tone_class("text", if skipped { INK_2 } else { INK })),
						)
						.children((!skipped).then(|| {
							View()
								.class("flex-row flex-wrap items-center justify-between gap-x-2")
								.child(
									Text(date.clone())
										.class("text-sm")
										.class(tone_class("text", INK_2)),
								)
								.child(
									Text(money)
										.class(FIGURES)
										.class("min-w-0 text-base")
										.class(tone_class("text", ink)),
								)
						}))
						.children(raw.map(|raw| {
							Text(raw)
								.class("text-[0.8125rem]")
								.class(tone_class("text", INK_3))
						}))
						.children(warning.map(|warning| {
							let ink = if skipped { INK_3 } else { NEEDS_MONEY_PEN };
							Text(warning).class("text-sm").class(tone_class("text", ink))
						})),
				);
			View()
				.class("relative gap-1 pb-2")
				.child(calm::row_rule(calm::Rule::Light))
				.child(cells)
				.children(
					(!skipped && row.input.amount_minor < 0 && ledger.account.on_budget).then(|| {
						let category = review.categories.get(&line);
						let category_name = category
							.and_then(|id| ledger.category(id))
							.unwrap_or_else(|| "Uncategorised".into());
						let key = name.trim().to_lowercase();
						let same_payee = review
							.preview
							.rows
							.iter()
							.filter(|other| {
								other.input.amount_minor < 0
									&& review.name(other).trim().to_lowercase() == key
							})
							.map(|row| row.line)
							.collect::<Vec<_>>();
						View()
							.class("gap-1 pl-7")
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
