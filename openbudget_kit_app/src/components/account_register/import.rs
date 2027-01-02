//! Review one statement, post its selected rows and retain their exact IDs.

use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;

use leptoskit::native::EventOutcome;
use leptoskit::native::FocusRequest;
use leptoskit::native::Role;
use leptoskit::prelude::*;
#[cfg(target_arch = "wasm32")]
use leptoskit_skribble::ink::tone_class;
use crate::remember_keyed;
use openbudget_api::ImportRow;
use openbudget_api::MAX_IMPORT_ROWS;
use openbudget_messages::En;
use openbudget_messages::Messages;
use leptoskit::reactive::UpdateUntracked;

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
use crate::services::intake::size_label;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::theme::*;

// The chooser refuses a limit over its own, so a larger one must not build.
#[cfg(target_arch = "wasm32")]
const _: () = assert!(import_csv::MAX_CSV_BYTES <= leptoskit_plugin_document_picker::MAX_BYTES);

/// The most rows sent in one import. Each batch is saved whole or not at
/// all, and the progress moves once for each.
const BATCH_ROWS: usize = 500;
/// The most text one batch carries, well under what the server accepts.
const BATCH_BYTES: usize = 1024 * 1024;
/// The most imported rows shown at once and selected for a bulk change,
/// which is also the most a bulk change or a batch delete accepts.
const AT_ONCE: usize = 200;
/// The unreadable rows a review lists before it only counts them.
const ERRORS_SHOWN: usize = 20;

#[derive(Clone)]
struct Review {
	preview: Arc<Preview>,
	duplicates: HashSet<usize>,
	excluded: HashSet<usize>,
	unverified: HashSet<usize>,
	categories: HashMap<usize, String>,
	payees: Arc<HashMap<usize, ImportPayee>>,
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
	Removing {
		done: usize,
		total: usize,
	},
}

/// What the account and its budget already say about a statement.
#[derive(Default)]
struct Known {
	/// For each row, whether the account has a movement like it, or `None`
	/// when that could not be checked.
	here: Vec<Option<bool>>,
	/// The category each payee files under.
	categories: HashMap<String, String>,
}

/// Asks about a whole statement in batches, so the requests grow with its
/// thousands of rows and not with each row or payee. `None` when the sheet
/// or the session has gone.
async fn look_up(
	ledger: &Ledger,
	account_id: &str,
	rows: &[PreviewRow],
	payees: &HashMap<usize, ImportPayee>,
	phase: RwSignal<Phase>,
) -> Option<Known> {
	let session = &ledger.ctx.session;
	let generation = session.generation();
	let mut known = Known::default();
	let mut asked = HashSet::new();
	for batch in rows.chunks(MAX_IMPORT_ROWS) {
		if phase.try_get_untracked().is_none() || session.generation() != generation {
			return None;
		}
		// Only spending from an on-budget account takes a category.
		let ids: Vec<_> = batch
			.iter()
			.filter(|row| ledger.account.on_budget && row.input.amount_minor < 0)
			.filter_map(|row| payees.get(&row.line)?.id.clone())
			.filter(|id| !asked.contains(id))
			.collect::<HashSet<_>>()
			.into_iter()
			.collect();
		let inputs: Vec<_> = batch.iter().map(|row| row.input.clone()).collect();
		let found = session
			.request(|client, token| {
				let (account_id, inputs, ids) =
					(account_id.to_owned(), inputs.clone(), ids.clone());
				async move {
					client
						.review_import(&token, &account_id, &inputs, &ids)
						.await
				}
			})
			.await;
		match found {
			Ok(found) => {
				let duplicates: HashSet<_> = found.duplicates.into_iter().collect();
				known
					.here
					.extend((0..batch.len()).map(|place| Some(duplicates.contains(&place))));
				known.categories.extend(found.categories);
				asked.extend(ids);
			}
			Err(_) => known.here.extend(batch.iter().map(|_| None)),
		}
	}
	Some(known)
}

/// Sets aside the rows the account already has, those repeated within the
/// file and those that could not be checked, and files the rest.
fn reviewed(
	preview: Preview,
	payees: HashMap<usize, ImportPayee>,
	known: &Known,
	on_budget: bool,
) -> Review {
	let mut duplicates = HashSet::new();
	let mut unverified = HashSet::new();
	let mut seen = HashSet::new();
	let mut categories = HashMap::new();
	for (row, here) in preview.rows.iter().zip(&known.here) {
		if *here == Some(true)
			|| !seen.insert((
				row.date,
				row.input.amount_minor,
				row.input.description.to_lowercase(),
			)) {
			duplicates.insert(row.line);
		}
		if here.is_none() {
			unverified.insert(row.line);
		}
		if on_budget
			&& row.input.amount_minor < 0
			&& !duplicates.contains(&row.line)
			&& !unverified.contains(&row.line)
			&& let Some(category) = payees
				.get(&row.line)
				.and_then(|payee| known.categories.get(payee.id.as_ref()?))
		{
			categories.insert(row.line, category.clone());
		}
	}
	Review {
		preview: Arc::new(preview),
		excluded: duplicates.union(&unverified).copied().collect(),
		duplicates,
		unverified,
		categories,
		payees: Arc::new(payees),
	}
}

fn review(ledger: &Ledger, preview: Preview, phase: RwSignal<Phase>, action: FocusRequest) {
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
			.filter_map(|payee| Some((payee.id?, payee.name)));
		let known = KnownPayees::new(known);
		let payees = preview
			.rows
			.iter()
			.map(|row| (row.line, clean_payee(&row.input.description, &known)))
			.collect();
		let Some(known) = look_up(&ledger, &account_id, &preview.rows, &payees, phase).await else {
			return;
		};
		let review = reviewed(preview, payees, &known, ledger.account.on_budget);
		if phase.try_set(Phase::Review(review)).is_none() {
			action.request();
		}
	});
}

/// One reviewed row as the server's batch import receives it: the payee
/// and category chosen in the review, the bank's own text kept in the memo
/// when the payee reads differently, and the statement's external ID, which
/// marks the movement as imported so Books can record it.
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
	input.envelope_id = review.categories.get(&row.line).cloned();
	input
}

/// The selected rows as the server receives them, with their CSV lines. A row
/// that repeats an earlier one says how many came before it, so each keeps an
/// identity of its own even when they travel in different batches.
fn outgoing(review: &Review) -> Vec<(usize, ImportRow)> {
	let mut counts = HashMap::new();
	review
		.selected()
		.map(|row| {
			let mut input = import_row(review, row);
			let count = counts
				.entry((row.date, input.amount_minor, input.description.clone()))
				.or_insert(0);
			input.occurrence = (*count > 0).then_some(*count);
			*count += 1;
			(row.line, input)
		})
		.collect()
}

/// Splits the rows into requests of a bounded number of rows and bytes.
fn batches(rows: &[(usize, ImportRow)]) -> Vec<&[(usize, ImportRow)]> {
	let mut batches = Vec::new();
	let (mut start, mut bytes) = (0, 0);
	for (index, (_, row)) in rows.iter().enumerate() {
		let size = row.description.len()
			+ row.payee_name.as_ref().map_or(0, String::len)
			+ row.memo.as_ref().map_or(0, String::len)
			+ row.external_id.as_ref().map_or(0, String::len);
		if index > start && (index - start == BATCH_ROWS || bytes + size > BATCH_BYTES) {
			batches.push(&rows[start..index]);
			(start, bytes) = (index, 0);
		}
		bytes += size;
	}
	if start < rows.len() {
		batches.push(&rows[start..]);
	}
	batches
}

/// Posts the selected rows in batches, so each keeps its external ID and
/// takes the category chosen in the review. The server answers which
/// transaction each row became, and those exact IDs are what "Remove these"
/// deletes, whichever batch they came in.
fn import(ledger: &Ledger, review: &Review, phase: RwSignal<Phase>, done: FocusRequest) {
	if !phase.with_untracked(|phase| matches!(phase, Phase::Review(_))) {
		return;
	}
	let sent = outgoing(review);
	let total = sent.len();
	let Some(id) = ledger.account.id.clone() else {
		return;
	};
	if total == 0 {
		return;
	}
	let ledger = ledger.clone();
	let mut report = Report {
		skipped: review.preview.rows.len() - total,
		duplicates: review.duplicates.intersection(&review.excluded).count(),
		..Report::default()
	};
	phase.set(Phase::Importing { done: 0, total });
	tasks::spawn(async move {
		let session = ledger.ctx.session.clone();
		let generation = session.generation();
		let mut added = Vec::new();
		let mut finished = 0;
		for batch in batches(&sent) {
			if session.generation() != generation {
				break;
			}
			let rows: Vec<_> = batch.iter().map(|(_, row)| row.clone()).collect();
			let result = session
				.request(|client, token| {
					let (id, rows) = (id.clone(), rows.clone());
					async move { client.import_rows(&token, &id, &rows).await }
				})
				.await;
			finished += batch.len();
			let lines = || batch.iter().map(|(line, _)| *line);
			match result {
				Ok(result) => {
					let failed: HashSet<_> = result
						.errors
						.iter()
						.filter_map(|error| error.split_once(':')?.0.trim().parse::<usize>().ok())
						.collect();
					let posted: HashSet<_> = result.inserted.iter().map(|one| one.row).collect();
					// Rows the server added without saying what they became.
					let unnamed = result.inserted_count.saturating_sub(posted.len());
					report.unknown.extend(
						lines()
							.enumerate()
							.filter(|(place, _)| !failed.contains(place) && !posted.contains(place))
							.map(|(_, line)| line)
							.take(unnamed),
					);
					report.failed.extend(
						lines()
							.enumerate()
							.filter(|(place, _)| failed.contains(place))
							.map(|(_, line)| line),
					);
					report.imported += result.inserted_count;
					report.duplicates += result.skipped_duplicate_count;
					report.skipped += result.skipped_duplicate_count;
					for one in result.inserted {
						let view = one.transaction;
						report.need_category += usize::from(
							ledger.account.on_budget
								&& view.transaction.amount_minor < 0
								&& view.lines.iter().all(|line| line.envelope_id.is_none()),
						);
						report.remaining.extend(view.transaction.id.clone());
						if added.len() <= AT_ONCE {
							added.push(view);
						}
					}
				}
				Err(SessionError::Request(openbudget_api::Error::Server {
					status: 400 | 403 | 404 | 409 | 422,
					..
				})) => report.failed.extend(lines()),
				Err(_) => {
					// It may have been saved. Nothing more is sent, since what
					// stopped this batch would likely stop the next.
					report.unknown.extend(lines());
					break;
				}
			}
			let _ = phase.try_set(Phase::Importing {
				done: finished,
				total,
			});
		}
		report
			.failed
			.extend(sent[finished..].iter().map(|(line, _)| *line));
		let name = &ledger.account.name;
		ledger
			.ctx
			.memory
			.update(|state| state.announce(report.summary(name)));
		// The register shows a few new rows at once, as it does one added by
		// hand, and reads its first page again after many.
		if report.remaining.len() > AT_ONCE {
			ledger.load(false);
		} else {
			if let Some(first) = added.first() {
				let input = super::selection::original_input(first);
				ledger.apply(&super::changes::Mutation::Create(input), added);
			}
			ledger.refresh_filter();
		}
		ledger.refresh_balances();
		if phase.try_set(Phase::Result(report)).is_none() {
			done.request();
		}
	});
}

/// Deletes one imported transaction. One that is already gone counts.
async fn remove_one(ledger: &Ledger, id: &str) -> bool {
	let result = ledger
		.ctx
		.session
		.request(|client, token| {
			let id = id.to_owned();
			async move { client.delete_transaction(&token, &id).await }
		})
		.await;
	matches!(
		result,
		Ok(())
			| Err(SessionError::Request(openbudget_api::Error::Server {
				status: 404,
				..
			}))
	)
}

fn remove(ledger: &Ledger, mut report: Report, phase: RwSignal<Phase>) {
	if !matches!(phase.get_untracked(), Phase::Result(_)) {
		return;
	}
	let total = report.remaining.len();
	phase.set(Phase::Removing { done: 0, total });
	let ledger = ledger.clone();
	tasks::spawn(async move {
		let session = ledger.ctx.session.clone();
		let generation = session.generation();
		let mut remaining = Vec::new();
		let mut done = 0;
		for batch in report.remaining.chunks(AT_ONCE) {
			if session.generation() != generation {
				break;
			}
			let result = session
				.request(|client, token| {
					let ids = batch.to_vec();
					async move { client.delete_transactions(&token, &ids).await }
				})
				.await;
			if result.is_err() {
				// One that is gone or locked keeps the whole batch, so each
				// is tried by itself.
				for id in batch {
					if !remove_one(&ledger, id).await {
						remaining.push(id.clone());
					}
				}
			}
			done += batch.len();
			let _ = phase.try_set(Phase::Removing { done, total });
		}
		remaining.extend_from_slice(&report.remaining[done..]);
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
	let review_focus = FocusRequest::new();
	let done_focus = FocusRequest::new();
	let choosing_account = remember_keyed(&key, || false);
	let phase = remember_keyed(&key, Phase::default);
	let shown = remember_keyed(&key, || AT_ONCE);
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
		Phase::Reviewing | Phase::Importing { .. } | Phase::Removing { .. }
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
	} else {
		body = body.child(Text(format!("Into {account_label}")).class("text-sm"));
	}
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
								.class(crate::theme::BG_PAPER)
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
										.class(crate::theme::TEXT_INK_2),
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
					.class("min-h-24! max-h-60! text-sm!")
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
				if source.len() > import_csv::MAX_CSV_BYTES as usize {
					error.set(En.register_import_too_long(&rows_limit(), &bytes_limit()));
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
					if preview.over_limit {
						error.set(En.register_import_too_long(&rows_limit(), &bytes_limit()));
					} else {
						error.set(String::new());
						shown.set(AT_ONCE);
						review(&flow, preview, phase, review_focus);
					}
				}
			});
			// A CSV the file door recognised goes straight to its review, as
			// pressing Review import would.
			if review_now && reason.is_none() {
				let start = start_review.clone();
				tasks::spawn(async move { start() });
			}
			body = body
				.child(calm::primary_with_reason(
					SketchPrimary("Review import")
						.enabled(reason.is_none())
						.on_press({
							let start = start_review.clone();
							move || start()
						}),
					reason.filter(|_| has_source),
				))
				// Before a file, the sheet says what follows it and what it reads.
				.children((!has_source).then(|| {
					View()
						.class("w-full gap-3 pt-2")
						.child(calm::section_heading("What happens next"))
						.child(calm::steps(&[
							(Icon::Import, crate::theme::SKY, "Add the file", "A CSV export from your bank's statements page."),
							(Icon::Check, crate::theme::MINT, "Check the rows", "Dates, amounts and payees, with duplicates set aside."),
							(Icon::Accounts, crate::theme::GRAPE, "Import", "The rows land in this account, ready to categorise."),
						], false))
						.child(
							Text(En.register_import_format(&rows_limit(), &bytes_limit()))
								.class("text-sm")
								.class(crate::theme::TEXT_INK_2),
						)
				}))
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
			let unread = review.preview.errors.len();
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
					shown,
				))
				.children(
					review
						.preview
						.errors
						.iter()
						.take(ERRORS_SHOWN)
						.cloned()
						.map(|message| Text(message).class("text-sm")),
				)
				.children((unread > ERRORS_SHOWN).then(|| {
					Text(En.register_import_errors_more((unread - ERRORS_SHOWN) as i64))
						.class("text-sm")
				}))
				.child(
					calm::action("Change file or columns")
						.on_press(move || phase.set(Phase::Source)),
				);
			let flow = ledger.clone();
			let submit = std::sync::Arc::new(move || import(&flow, &review, phase, done_focus));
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
		Phase::Removing { done, total } => {
			body = body.child(
				Text(En.register_import_removing(done as i64, total as i64)).role(Role::Status),
			)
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
							// A bulk change works on rows the register has, so
							// one too large to show selects nothing.
							if imported.len() <= AT_ONCE {
								finish.replace_checked(imported.iter().cloned());
							}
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

/// CSV lines as a sentence names them, each run as its first and last.
fn lines(rows: &[usize]) -> String {
	let mut rows = rows.to_vec();
	rows.sort_unstable();
	rows.chunk_by(|a, b| a + 1 == *b)
		.map(|run| match run {
			[first, .., last] => format!("{first}–{last}"),
			_ => run[0].to_string(),
		})
		.collect::<Vec<_>>()
		.join(", ")
}

/// The row limit as the sheet writes it.
fn rows_limit() -> String {
	format!(
		"{},{:03}",
		import_csv::MAX_ROWS / 1000,
		import_csv::MAX_ROWS % 1000
	)
}

/// The file limit as the sheet writes it.
fn bytes_limit() -> String {
	size_label(u64::from(import_csv::MAX_CSV_BYTES))
}

/// The budget's payees by their name in lower case.
struct KnownPayees(HashMap<String, (String, String)>);

impl KnownPayees {
	fn new(payees: impl IntoIterator<Item = (String, String)>) -> Self {
		let mut known = HashMap::new();
		for (id, name) in payees {
			known.entry(name.to_lowercase()).or_insert((id, name));
		}
		Self(known)
	}
}

fn clean_payee(raw: &str, known: &KnownPayees) -> ImportPayee {
	let tidy = raw.split_whitespace().collect::<Vec<_>>().join(" ");
	let base = tidy.rsplit_once(' ').and_then(|(name, suffix)| {
		(suffix.len() >= 3 && suffix.bytes().all(|byte| byte.is_ascii_digit())).then_some(name)
	});
	let prior = |candidate: &str| known.0.get(&candidate.to_lowercase());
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
	shown: RwSignal<usize>,
) -> Element {
	let total = review.preview.rows.len();
	let count = shown.get().min(total);
	let payee_key = |review: &Review, row: &PreviewRow| review.name(row).trim().to_lowercase();
	// How many rows each payee's category could be applied to.
	let mut spending = HashMap::new();
	for row in &review.preview.rows {
		if row.input.amount_minor < 0 {
			*spending.entry(payee_key(review, row)).or_insert(0_usize) += 1;
		}
	}
	let table = View().role(Role::Table).aria_label("CSV preview").children(
		review.preview.rows.iter().take(count).map(|row| {
			let line = row.line;
			let money = budget_amount(row.input.amount_minor, &ledger.account.currency_code);
			let date = crate::components::calendar::day_month(row.date);
			let name = review.name(row).to_owned();
			let raw = (name != row.input.description).then(|| row.input.description.clone());
			let key = payee_key(review, row);
			let shared = spending.get(&key).is_some_and(|rows| *rows > 1);
			let category = review.categories.get(&line);
			let category_name = category
				.and_then(|id| ledger.category(id))
				.unwrap_or_else(|| "Uncategorised".into());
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
			let cells = View()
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
				.child(Text(date.clone()).class("text-[0.8125rem]"))
				.child(
					View()
						.class("min-w-0 flex-1 gap-1")
						.child(Text(name.clone()).class("text-sm"))
						.children(raw.map(|raw| {
							Text(raw)
								.class("text-[0.8125rem]")
								.class(crate::theme::TEXT_INK_3)
						}))
						.children(warning.map(|warning| {
							Text(warning)
								.class("text-[0.8125rem]")
								.class(crate::theme::TEXT_INK_3)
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
							.children(category.cloned().filter(|_| shared).map(|category| {
								let key = key.clone();
								calm::action("Apply to all rows with this payee")
									.aria_label(format!("Apply to all rows with payee {name}"))
									.on_press(move || {
										phase.update(|phase| {
											if let Phase::Review(review) = phase {
												let lines: Vec<_> = review
													.preview
													.rows
													.iter()
													.filter(|row| {
														row.input.amount_minor < 0
															&& payee_key(review, row) == key
													})
													.map(|row| (row.line, category.clone()))
													.collect();
												review.categories.extend(lines);
											}
										})
									})
							}))
					}),
				)
		}),
	);
	View().child(table).children((count < total).then(|| {
		View()
			.class("items-start gap-1")
			.child(
				Text(En.register_import_shown(count as i64, total as i64))
					.class("text-sm")
					.class(crate::theme::TEXT_INK_2),
			)
			.child(
				calm::action(En.register_import_show_more())
					.on_press(move || shown.update(|shown| *shown += AT_ONCE)),
			)
	}))
}

#[cfg(target_arch = "wasm32")]
fn pick_file(csv: RwSignal<String>, columns: RwSignal<Vec<Column>>, error: RwSignal<String>) {
	use leptoskit_plugin_document_picker::Options;
	use leptoskit_plugin_document_picker::{self as picker};
	let options = Options::new(import_csv::MAX_CSV_BYTES).expect("valid CSV size limit");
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
				let _ = error.try_set(En.register_import_file_failed(&bytes_limit()));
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
		let known = KnownPayees::new([("corner".to_owned(), "Corner Fresh".to_owned())]);
		let match_ = clean_payee("CORNER FRESH 0442", &known);
		assert_eq!(match_.name, "Corner Fresh");
		assert_eq!(match_.id.as_deref(), Some("corner"));
		assert_eq!(clean_payee("Station 5", &known).name, "Station 5");
	}

	#[test]
	fn a_reviewed_row_keeps_its_external_id_payee_and_bank_text() {
		let preview = import_csv::parse(
			"Date,Description,Amount,External ID\n2026-03-03,CORNER FRESH 0442,-46.18,FX-1\n2026-03-04,Salary,1200,",
			openbudget_money::currency_for_code("GBP").unwrap(),
		);
		let review = Review {
			payees: Arc::new(HashMap::from([(
				2,
				ImportPayee {
					name: "Corner Fresh".into(),
					id: Some("corner".into()),
				},
			)])),
			duplicates: HashSet::new(),
			excluded: HashSet::new(),
			unverified: HashSet::new(),
			categories: HashMap::from([(2, "food".into())]),
			preview: Arc::new(preview),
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
		assert_eq!(rows[0].envelope_id.as_deref(), Some("food"));
		// Without an ID column the server derives one, which still marks the
		// movement as imported.
		assert_eq!(rows[1].external_id, None);
		assert_eq!(rows[1].memo, None);
	}

	fn statement(csv: &str) -> Review {
		let preview = import_csv::parse(csv, openbudget_money::currency_for_code("GBP").unwrap());
		Review {
			preview: Arc::new(preview),
			duplicates: HashSet::new(),
			excluded: HashSet::new(),
			unverified: HashSet::new(),
			categories: HashMap::new(),
			payees: Arc::default(),
		}
	}

	#[test]
	fn repeated_rows_count_across_the_statement_and_not_the_batch() {
		let mut csv = String::from("Date,Description,Amount\n");
		for row in 0..1_200 {
			let description = if row % 600 == 0 {
				"Coffee".into()
			} else {
				format!("Shop {row}")
			};
			csv.push_str(&format!("2026-03-03,{description},-5\n"));
		}
		csv.push_str("2026-03-03,Coffee,-6\n2026-03-03,Coffee,-5\n");
		let sent = outgoing(&statement(&csv));
		let repeated: Vec<_> = sent
			.iter()
			.filter_map(|(line, row)| Some((*line, row.occurrence?)))
			.collect();
		assert_eq!(repeated, [(602, 1), (1_203, 2)]);

		let batches = batches(&sent);
		assert_eq!(
			batches.iter().map(|batch| batch.len()).collect::<Vec<_>>(),
			[500, 500, 202]
		);
		assert!(batches.concat().iter().map(|(line, _)| *line).eq(2..=1_203));
	}

	#[test]
	fn a_batch_is_bounded_by_its_text_as_well() {
		let long = "x".repeat(BATCH_BYTES / 4);
		let rows: Vec<_> = (0..10)
			.map(|line| {
				let date = "2026-03-03T00:00:00.000Z".to_owned();
				(line, ImportRow::new(date, -1, long.clone(), None))
			})
			.collect();
		let sizes: Vec<_> = batches(&rows).iter().map(|batch| batch.len()).collect();
		assert_eq!(sizes, [4, 4, 2]);
		assert!(batches(&[]).is_empty());
	}

	#[test]
	fn a_review_sets_aside_known_repeated_and_unchecked_rows() {
		let preview = import_csv::parse(
			"Date,Description,Amount\n2026-03-03,Shop,-1\n2026-03-03,Shop,-2\n2026-03-03,SHOP,-2\n\
			 2026-03-03,Shop,-3\n2026-03-03,Shop,4\n2026-03-03,Other,-5",
			openbudget_money::currency_for_code("GBP").unwrap(),
		);
		let payees = || {
			(2..=7)
				.map(|line| {
					let id = (line < 7).then(|| "shop".to_owned());
					(
						line,
						ImportPayee {
							name: "Shop".into(),
							id,
						},
					)
				})
				.collect()
		};
		let known = Known {
			here: vec![
				Some(true),
				Some(false),
				Some(false),
				None,
				Some(false),
				Some(false),
			],
			categories: HashMap::from([("shop".into(), "food".into())]),
		};
		let review = reviewed(preview.clone(), payees(), &known, true);
		assert_eq!(review.duplicates, HashSet::from([2, 4]));
		assert_eq!(review.unverified, HashSet::from([5]));
		assert_eq!(review.excluded, HashSet::from([2, 4, 5]));
		// Only spending that will be imported, from a payee with a category.
		assert_eq!(review.categories, HashMap::from([(3, "food".into())]));
		assert!(
			reviewed(preview, payees(), &known, false)
				.categories
				.is_empty()
		);
	}

	#[test]
	fn runs_of_lines_read_as_ranges() {
		assert_eq!(lines(&[7, 2, 3, 4, 9, 10]), "2–4, 7, 9–10");
	}

	#[test]
	fn included_rows_keep_csv_line_identity_and_order() {
		let preview = import_csv::parse(
			"Date,Description,Amount\n2026-12-01,A,-2\nbad,skip,4\n2026-12-02,B,-3\n2026-12-02,C,-4",
			openbudget_money::currency_for_code("GBP").unwrap(),
		);
		let mut review = Review {
			preview: Arc::new(preview),
			duplicates: HashSet::from([4]),
			excluded: HashSet::from([4, 5]),
			unverified: HashSet::new(),
			categories: HashMap::new(),
			payees: Arc::default(),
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
