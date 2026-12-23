//! Category details and the unselected month's summary.

use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::BudgetMonth;
use openbudget_api::EnvelopeMonth;
use openbudget_api::TransactionQuery;
use openbudget_api::TransactionView;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::balances::budget_amount;
use crate::components::calm::Rule;
use crate::components::calm::{self};
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::icon_button;
pub(crate) use crate::components::ledger_layout::pane;
use crate::components::ledger_layout::pencil_mark;
use crate::components::ledger_layout::{self};
use crate::components::plan_money::Money;
use crate::components::plan_table::Selection;
use crate::components::plan_table::{self};
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::*;

/// A Plan sheet as tall as its content: details, previews and moves.
pub(crate) fn sheet(
	title: &str,
	content: impl Into<ledger_layout::Parts>,
	close: impl Fn() + Send + Sync + Clone + 'static,
) -> Element {
	ledger_layout::sheet(
		title,
		"plan-sheet",
		ledger_layout::Form::Fit,
		content,
		close,
	)
}

/// A Plan sheet as tall as the screen leaves, for a search field and its
/// results.
pub(crate) fn tall_sheet(
	title: &str,
	content: impl Into<ledger_layout::Parts>,
	close: impl Fn() + Send + Sync + Clone + 'static,
) -> Element {
	ledger_layout::sheet(
		title,
		"plan-sheet",
		ledger_layout::Form::Full,
		content,
		close,
	)
}

pub(crate) fn close_button(label: &str, close: impl Fn() + Send + Sync + 'static) -> Element {
	icon_button(label, Icon::Close).on_press(close)
}

/// Which categories make up "Still needed", largest first: the same ones the
/// Needs money filter shows and Fill would top up.
fn needed_by(rows: &[&EnvelopeMonth], currency: &str) -> Option<String> {
	let mut short: Vec<_> = rows
		.iter()
		.filter(|row| row.goal_underfunded_minor > 0)
		.map(|row| (row.envelope.name.as_str(), row.goal_underfunded_minor))
		.collect();
	if short.is_empty() {
		return None;
	}
	short.sort_by_key(|(_, minor)| std::cmp::Reverse(*minor));
	let more = short.len().saturating_sub(3);
	let mut words = short
		.iter()
		.take(3)
		.map(|(name, minor)| format!("{name} {}", budget_amount(*minor, currency)))
		.collect::<Vec<_>>()
		.join(" · ");
	if more > 0 {
		words.push_str(&format!(" · {more} more"));
	}
	Some(words)
}

pub(crate) fn glance(month: &BudgetMonth, selection: &Selection, money: &Money) -> Element {
	let currency = &month.currency_code;
	let visible_rows: Vec<&EnvelopeMonth> = plan_table::rows(month).collect();
	let need = visible_rows
		.iter()
		.map(|row| row.goal_underfunded_minor.max(0))
		.fold(0_i64, i64::saturating_add);
	let mut details = View()
		.class("gap-3")
		.child(Heading(2, "At a glance").class(DISPLAY).class("text-xl"))
		.child(calm::data_row(
			"Assigned this month",
			None,
			&budget_amount(month.summary.allocated_minor, currency),
		))
		.child(calm::data_row(
			"Still needed",
			needed_by(&visible_rows, currency).map(|words| {
				Text(words)
					.class("text-[0.8125rem]")
					.class(TEXT_INK_2)
			}),
			&budget_amount(need, currency),
		));
	let overspent: Vec<_> = visible_rows
		.iter()
		.copied()
		.filter(|row| row.available_minor < 0)
		.collect();
	if !overspent.is_empty() {
		let mut alert = View()
			.class("gap-2 rounded-xl border-2 px-3 py-2.5")
			.class(crate::theme::BORDER_OVERSPENT_PEN)
			.class(crate::theme::BG_CORAL_WASH)
			.child(
				View()
					.class("flex-row items-center gap-1.5")
					.child(Icon::Alert.draw("size-4 shrink-0", OVERSPENT_PEN))
					.child(
						Heading(3, "Overspent")
							.class(DISPLAY)
							.class("text-base")
							.class(TEXT_OVERSPENT_PEN),
					),
			);
		for row in overspent {
			let Some(id) = row.envelope.id.clone() else {
				continue;
			};
			let selection = selection.clone();
			alert = alert.child(
				View()
					.class("flex-row items-center gap-2")
					.child(Text(row.envelope.name.clone()).class("min-w-0 flex-1 text-sm font-semibold"))
					// The marker sits in a column of its own so it centres on
					// the row as the table's markers do.
					.child(
						View()
							.class("min-h-11 justify-center")
							.child(calm::money_marker(
								MoneyState::Overspent,
								&budget_amount(row.available_minor, currency),
								"text-sm",
								"size-3.5",
								33,
							)),
					)
					.children((!money.blocked()).then(|| {
						let name = row.envelope.name.clone();
						calm::action("Cover").on_press(move || selection.cover(&id, &name))
					})),
			);
		}
		details = details.child(alert);
	}
	// Where this month's plan sends the money, largest first, each category
	// in the hue it wears on every screen.
	let mut assigned: Vec<_> = visible_rows
		.iter()
		.filter(|row| row.allocated_minor > 0)
		.map(|row| (row.envelope.name.clone(), row.allocated_minor))
		.collect();
	assigned.sort_by_key(|(_, minor)| std::cmp::Reverse(*minor));
	if !assigned.is_empty() {
		let total: i64 = assigned.iter().map(|(_, minor)| *minor).sum();
		let hues = crate::theme::category_hues(month.envelopes.iter().map(|row| row.envelope.name.as_str()));
		// Six fit as they are; past that the smallest share one row.
		let named = if assigned.len() <= 6 { assigned.len() } else { 5 };
		let mut shares: Vec<_> = assigned
			.iter()
			.take(named)
			.map(|(name, minor)| {
				crate::components::charts::Share::new(
					name.clone(),
					*minor,
					hues.get(name).copied().unwrap_or_else(|| crate::theme::hue_for(name)),
				)
			})
			.collect();
		let rest: i64 = assigned.iter().skip(named).map(|(_, minor)| *minor).sum();
		if rest > 0 {
			shares.push(crate::components::charts::Share::new(
				format!("{} more", assigned.len() - named),
				rest,
				crate::theme::Hue {
					pen: crate::theme::CONTROL,
					wash: crate::theme::MIST_2,
					fill: crate::theme::CONTROL,
				},
			));
		}
		details = details
			.child(calm::rule(Rule::Light))
			.child(Heading(3, "Where the plan sends it").class(DISPLAY).class("text-lg"))
			.child(
				crate::components::charts::ShareBar::new(
					"plan-glance-shares",
					format!(
						"{} assigned this month, largest first: {}.",
						budget_amount(total, currency),
						assigned
							.iter()
							.take(5)
							.map(|(name, minor)| format!("{name} {}", budget_amount(*minor, currency)))
							.collect::<Vec<_>>()
							.join(", ")
					),
					currency.clone(),
					shares,
				)
				.render(),
			);
	}
	// The bills on their way, on the wide rail only: the phone has no rail.
	if crate::navigation::table_width() {
		let session = money.session();
		let today = session
			.budget_entity(&month.entity_id)
			.and_then(|entity| crate::services::entity_today(&entity.time_zone))
			.or_else(|| crate::services::entity_today("UTC"));
		if let Some(coming) = crate::components::plan_upcoming::tile(month, session, today) {
			details = details.child(calm::rule(Rule::Light)).child(coming);
		}
	}
	details
}

/// A small outlined action, drawn like "Change target", so an action beside
/// a figure reads as a button and not as more words.
fn pill(label: &str) -> Element {
	// The pill is a view around the label: native labels draw no padding.
	Pressable(label.to_owned())
		.class("min-h-11 shrink-0 justify-center")
		.child(
			View()
				.class("rounded-[0.6875rem] border px-3 py-1")
				.class(BORDER_CONTROL)
				.child(Text(label.to_owned()).class("text-[0.8125rem] font-semibold")),
		)
}

/// The selected category's details, or the month at a glance when none is
/// selected: a header that stays put above the scrolling body, when there is
/// a category to name and close.
pub(crate) fn inspector(
	month: &BudgetMonth,
	selection: &Selection,
	session: &Session,
	money: &Money,
) -> (Option<Element>, Element) {
	let Some(row) = plan_table::rows(month).find(|row| {
		row.envelope.id.as_ref() == selection.route.cat.as_ref() && row.envelope.id.is_some()
	}) else {
		return (None, glance(month, selection, money));
	};
	let currency = &month.currency_code;
	let close = {
		let selection = selection.clone();
		move || selection.close()
	};
	let tools = selection.clone();
	let id = row.envelope.id.clone();
	let target = selection.clone();
	let target_id = id.clone();
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(
			Heading(2, row.envelope.name.clone())
				.class(DISPLAY)
				.class("min-w-0 flex-1").class(crate::theme::SHEET_TITLE),
		)
		.child(
			icon_button("Category actions", Icon::More)
				.on_press(move || tools.open_sheet("manage", id.as_deref())),
		)
		.child(close_button("Close category", close));
	let mut details = View()
		.class("gap-3")
		.child(calm::money_headline(
			"Available",
			&budget_amount(row.available_minor, currency),
			plan_table::state(row),
			None,
			plan_table::status(row, currency),
		))
		.child(Text(plan_table::status(row, currency)).class("text-sm"));
	let target_label = if row.goal.is_some() {
		"Change target"
	} else {
		"Set a target"
	};
	let target_control = pill(target_label)
		.on_press(move || target.open_sheet("target", target_id.as_deref()));
	if let Some(goal) = &row.goal {
		details = details
			.child(
				View()
					.class("flex-row items-center justify-between gap-2")
					.child(Heading(3, "Target").class(DISPLAY).class("text-lg"))
					.child(target_control),
			)
			.child(Text(target_words(goal, currency)).class("text-base font-semibold"))
			.child(plan_table::bar(row))
			.child(bar_legend(row, currency));
	} else {
		details = details.child(target_control.class("self-start"));
	}
	if !money.read_only {
		let overlay = selection.clone();
		let row_id = row.envelope.id.clone();
		let move_money = (!money.blocked() && row.available_minor != 0).then(|| {
			let (label, sheet) = if row.available_minor < 0 {
				("Cover", "cover")
			} else {
				("Move money", "move")
			};
			let name = row.envelope.name.clone();
			SketchButton(label)
				.class("w-auto px-3 py-1")
				.on_press(move || {
					match (sheet, row_id.as_deref()) {
						("cover", Some(id)) => overlay.cover(id, &name),
						(sheet, id) => overlay.open_sheet(sheet, id),
					}
				})
		});
		let quick = selection.clone();
		let quick_id = row.envelope.id.clone();
		// One primary action: assigning what the target still needs when it
		// needs something, otherwise Quick budget.
		let needs = row.goal_underfunded_minor > 0 && !money.blocked();
		let quick_budget = (!money.blocked()).then(|| {
			let button = if needs {
				SketchButton(En.plan_quick_open())
			} else {
				SketchPrimary(En.plan_quick_open())
			};
			button
				.test_id("plan-quick-open")
				.class("w-auto px-3 py-1")
				.on_press(move || quick.open_sheet("quick", quick_id.as_deref()))
		});
		let assign = money.clone();
		let selected = row.clone();
		let assign_to_target = needs.then(|| {
			SketchPrimary(format!(
				"Assign {}",
				budget_amount(row.goal_underfunded_minor, currency)
			))
			.class("w-auto px-3 py-1")
			.on_press(move || assign.target(&selected))
		});
		details = details
			.child(
				View()
					.class("flex-row flex-wrap gap-2")
					.children(assign_to_target)
					.children(move_money),
			)
			.child(
				// On a phone the assignment is changed here: a labelled field,
				// not a stray figure under the buttons.
				View()
					.class("flex-row flex-wrap items-center justify-between gap-x-3 gap-y-1 rounded-lg px-3 py-2 min-[900px]:hidden")
					.class(BG_MIST)
					.child(
						View()
							.class("min-w-0 gap-0.5")
							.child(Text("Assigned this month").class("text-base font-semibold"))
							.child(
								Text("Tap the amount to change it")
									.class("text-[0.8125rem]")
									.class(TEXT_INK_2),
							),
					)
					.child(money.edit_cell(row, month, !selection.table_layout, |_, _| {})),
			)
			// Below the assigned field, so a phone's keypad keeps its place.
			.children(quick_budget.map(|button| button.class("self-start")));
	}
	let body = details
		.child(calm::rule(Rule::Light))
		.child(
			Heading(3, "This month’s breakdown")
				.class(DISPLAY)
				.class("text-lg"),
		)
		.children(
			[
				("Carried over", row.carryover_minor),
				("Assigned", row.allocated_minor),
				("Activity", row.activity_minor),
				("Available", row.available_minor),
			]
			.map(|(label, minor)| {
				let shown = if label == "Activity" {
					crate::components::balances::activity_amount(minor, currency)
				} else {
					budget_amount(minor, currency)
				};
				calm::data_row(label, None, &shown)
			}),
		)
		.child(calm::rule(Rule::Light))
		.child(
			Heading(3, "Recent activity")
				.class(DISPLAY)
				.class("text-lg"),
		)
		.child(activity(session, month, row))
		.child(calm::rule(Rule::Light))
		.child(note(row, selection, money));
	(Some(header), body)
}

/// The category's note with the control that edits it, as the earlier
/// app's category screen had: the note, or a hint when there is none.
fn note(row: &EnvelopeMonth, selection: &Selection, money: &Money) -> Element {
	let written = row
		.envelope
		.note
		.as_ref()
		.map(|note| note.trim())
		.filter(|note| !note.is_empty());
	let edit = (!money.read_only).then(|| {
		let open = selection.clone();
		let id = row.envelope.id.clone();
		pill(if written.is_some() {
			En.plan_note_edit()
		} else {
			En.plan_note_add()
		})
		.test_id("plan-note-edit")
		.on_press(move || open.open_sheet("note", id.as_deref()))
	});
	View()
		.class("gap-1")
		.child(
			View()
				.class("flex-row items-center justify-between gap-2")
				.child(
					Heading(3, En.plan_note_heading())
						.class(DISPLAY)
						.class("text-lg"),
				)
				.children(edit),
		)
		.child(match written {
			Some(note) => Text(note.to_owned()).test_id("plan-note").class("text-sm"),
			None => {
				Text(En.plan_note_empty())
					.class("text-sm")
					.class(TEXT_INK_2)
			}
		})
}

/// The target in words: how much, and by when or how often.
fn target_words(goal: &openbudget_api::EnvelopeGoal, currency: &str) -> String {
	use openbudget_api::EnvelopeGoalKind;
	let amount = budget_amount(goal.amount_minor, currency);
	match goal.kind {
		EnvelopeGoalKind::MonthlyFunding => format!("{amount} every month"),
		EnvelopeGoalKind::TargetBalance => format!("Keep {amount} here"),
		EnvelopeGoalKind::TargetByDate => {
			let by = goal
				.target_date
				.as_deref()
				.and_then(|date| chrono::NaiveDate::parse_from_str(date.get(..10)?, "%Y-%m-%d").ok())
				.map(|date| date.format(" by %-d %b %Y").to_string())
				.unwrap_or_default();
			format!("Save {amount}{by}")
		}
	}
}

/// What the bar above it shows, in words beside a swatch of each mark:
/// solid for spent, hachure for what is still held, the empty track for
/// what the target still needs.
fn bar_legend(row: &EnvelopeMonth, currency: &str) -> Element {
	let pen = plan_table::state(row).pen();
	let swatch = |solid: bool| {
		let mark = View().class("size-3 shrink-0 rounded-sm").aria_hidden(true);
		if solid {
			mark.class(tone_class("bg", pen))
		} else {
			mark.class("border-2").class(tone_class("border", pen))
		}
	};
	let item = |solid: bool, words: String| {
		View()
			.class("flex-row items-center gap-1.5")
			.child(swatch(solid))
			.child(Text(words).class("text-sm"))
	};
	let spent = row.activity_minor.saturating_neg().max(0);
	let mut legend = View().class("flex-row flex-wrap gap-x-4 gap-y-1");
	if row.available_minor < 0 {
		return legend.child(item(
			true,
			format!("Overspent by {}", budget_amount(-row.available_minor, currency)),
		));
	}
	// Where the money on the bar came from, so "left" adds up.
	if row.carryover_minor != 0 {
		legend = legend.child(
			Text(format!(
				"{} carried in + {} assigned",
				budget_amount(row.carryover_minor, currency),
				budget_amount(row.allocated_minor, currency)
			))
			.class("w-full text-sm")
			.class(TEXT_INK_2),
		);
	}
	legend = legend
		.child(item(true, format!("{} spent", budget_amount(spent, currency))))
		.child(item(
			false,
			format!("{} left", budget_amount(row.available_minor, currency)),
		));
	if row.goal_underfunded_minor > 0 {
		legend = legend.child(
			Text(format!(
				"{} still needed",
				budget_amount(row.goal_underfunded_minor, currency)
			))
			.class("text-sm")
			.class(TEXT_INK_2),
		);
	}
	legend
}

fn activity(session: &Session, month: &BudgetMonth, row: &EnvelopeMonth) -> Element {
	let Some(id) = row.envelope.id.as_ref() else {
		return View();
	};
	let scope = (session.generation(), &month.entity_id, month.month, id);
	let result = remember_keyed(&scope, || None::<Result<Vec<TransactionView>, ()>>);
	let mut query = TransactionQuery::new(month.entity_id.clone());
	query.envelope_id = Some(id.clone());
	query.limit = 5;
	if let Some(date) = crate::routes::budgets::entity_id::plan::month_date(month.month) {
		query.from_date = Some(format!("{}T00:00:00.000Z", date.format("%Y-%m-%d")));
		query.to_date = date
			.checked_add_months(chrono::Months::new(1))
			.and_then(|date| date.pred_opt())
			.map(|date| format!("{}T00:00:00.000Z", date.format("%Y-%m-%d")));
	}
	let fetch = {
		let session = session.clone();
		move || {
			let session = session.clone();
			let query = query.clone();
			result.set(None);
			tasks::spawn(async move {
				let value = session
					.request(move |client, token| {
						let query = query.clone();
						async move { client.list_transactions(&token, &query).await }
					})
					.await
					.map(|page| page.items)
					.map_err(|_| ());
				result.try_update(|state| *state = Some(value));
			});
		}
	};
	let initial = fetch.clone();
	let _started = remember_keyed(&scope, move || {
		initial();
		true
	});
	match result.get() {
		None => {
			View()
				.test_id("plan-activity-pencil")
				.aria_label("Loading recent activity")
				.class("gap-1")
				.child(pencil_mark("M1 12 Q44 10 99 12", "h-4 w-2/3"))
				.child(pencil_mark("M1 12 Q44 10 99 12", "h-4 w-1/2"))
		}
		Some(Err(())) => {
			calm::error_retry("Could not load recent activity. Your plan is safe.", fetch)
		}
		Some(Ok(ref transactions)) if transactions.is_empty() => {
			Text("No recent activity.").class("text-sm")
		}
		Some(Ok(transactions)) => {
			View().children(transactions.into_iter().map(|view| {
				let label = view
					.payee_name
					.or(view.transaction.description)
					.unwrap_or(view.account_name);
				let minor = view
					.lines
					.iter()
					.filter(|line| line.envelope_id.as_ref() == Some(id))
					.filter_map(|line| {
						line.base_amount_minor.or_else(|| {
							(view.account_currency_code == month.currency_code)
								.then_some(line.amount_minor)
								.flatten()
						})
					})
					.reduce(i64::saturating_add);
				match minor {
					Some(minor) => {
						calm::data_row(
							&label,
							None,
							&crate::components::balances::activity_amount(minor, &month.currency_code),
						)
					}
					None => Text(label).class("text-sm"),
				}
			}))
		}
	}
}

/// The keys Plan answers, as its shortcut sheet and Settings list them.
pub(crate) const PLAN_SHORTCUTS: [(&str, &str); 14] = [
	("Move between categories", "Up, Down, Home, End"),
	("Edit the assigned amount", "Enter, F2 or a digit"),
	("Save and keep typing", "Tab or Shift+Tab"),
	("Assign to target", "="),
	("Assign the rest", "R"),
	("Adjust by ten or one", "Shift+Left/Right or Alt+Left/Right"),
	("Move money", "M"),
	("Cover overspending", "C"),
	("Fill what's needed", "F"),
	("Previous or next month", "[ or ]"),
	(
		"Jot: go to a category or add spending",
		"Command+K, Ctrl+K or /",
	),
	("Undo", "Command+Z or Ctrl+Z"),
	("Redo", "Shift+Command+Z or Ctrl+Y"),
	("Close a sheet or cancel an edit", "Escape"),
];

/// Keys written as drawn keycaps: each key or chord in its own cap.
pub(crate) fn keycaps(keys: &str) -> Element {
	let caps = keys
		.split(", ")
		.flat_map(|part| part.split(" or "))
		.map(|key| {
			View()
				.class("min-w-7 items-center rounded-md border-2 px-1.5")
				.class(BORDER_RULE)
				.class(BG_MIST)
				.child(Text(glyphs(key)).class(FIGURES).class("text-[0.8125rem] leading-6"))
		});
	// When the caps wrap under their label they stay on the right edge,
	// in line with every other row's.
	View().class("ml-auto flex-row flex-wrap justify-end gap-1").children(caps)
}

/// A key as its cap prints it: arrows and modifiers as their symbols.
/// The row's label still says the words for a screen reader.
fn glyphs(key: &str) -> String {
	key.replace("Left/Right", "← →")
		.replace("Shift+", "⇧ ")
		.replace("Command+", "⌘ ")
		.replace("Ctrl+", "Ctrl ")
		.replace("Alt+", "⌥ ")
		.replace("Escape", "Esc")
		.replace("Enter", "↵ Enter")
		.split(' ')
		.map(|word| match word {
			"Up" => "↑",
			"Down" => "↓",
			other => other,
		})
		.collect::<Vec<_>>()
		.join(" ")
}

pub(crate) fn shortcuts(selection: &Selection) -> Element {
	let close = selection.clone();
	let body = View()
		.class("gap-3")
		.child(
			View()
				.class("flex-row items-center justify-between")
				.child(
					Heading(2, "Plan keyboard shortcuts")
						.class(DISPLAY)
						.class("text-xl"),
				)
				.child(close_button("Close shortcuts", move || close.close_sheet())),
		)
		.children((!crate::navigation::table_width()).then(|| {
			Text("These keys work with a keyboard attached. On a touch screen, tap a category and use its buttons instead.")
				.class("text-sm")
				.class(TEXT_INK_2)
		}))
		// The rows sit ruled edge to edge, so every key fits a laptop
		// screen without scrolling.
		.child(View().children(PLAN_SHORTCUTS.map(|(label, keys)| {
			View()
				.class("relative min-h-11 flex-row flex-wrap items-center justify-between gap-x-3 gap-y-1 py-1.5")
				.aria_label(format!("{label}: {keys}"))
				.child(calm::row_rule(Rule::Light))
				.child(Text(label).aria_hidden(true).class("min-w-0 shrink text-sm font-semibold"))
				.child(keycaps(keys).aria_hidden(true))
		})));
	let close = selection.clone();
	sheet(
		"Plan keyboard shortcuts",
		ledger_layout::Parts::titled(body),
		move || close.close_sheet(),
	)
}

pub(crate) fn jump(month: &BudgetMonth, selection: &Selection) -> Element {
	let query = remember(String::new);
	let matching = query.get().trim().to_lowercase();
	let rows: Vec<_> = plan_table::rows(month)
		.filter(|row| row.envelope.name.to_lowercase().contains(&matching))
		.filter_map(|row| {
			Some((
				row.envelope.id.as_ref()?.clone(),
				row.envelope.name.clone(),
				row.available_minor,
				plan_table::state(row),
				row.envelope.category_id.clone(),
			))
		})
		.collect();
	let group_name = |id: &str| {
		month
			.categories
			.iter()
			.find(|group| group.id.as_deref() == Some(id))
			.map(|group| group.name.clone())
	};
	let go = {
		let select = selection.clone();
		move |id: &str| {
			select.focused.set(Some(id.to_owned()));
			select.navigation.replace(crate::routes::Plan {
				cat: Some(id.to_owned()),
				sheet: None,
				f: None,
				..select.route.clone()
			});
			select.focus.request();
		}
	};
	let first = rows.first().map(|(id, ..)| id.clone());
	let mut previous_group: Option<String> = None;
	let currency = month.currency_code.clone();
	let follow = go.clone();
	let field = crate::components::calm_forms::submits(
		TextInput()
			.id("plan-jump-query")
			.aria_label("Find a category")
			.placeholder("Type a category name")
			.value(query.get())
			.on_change(move |value| query.set(value.to_owned())),
		move || {
			if let Some(id) = &first {
				follow(id);
			}
		},
	);
	let hues = crate::theme::category_hues(month.envelopes.iter().map(|row| row.envelope.name.as_str()));
	let tile_marks = plan_table::category_marks(month);
	let close = selection.clone();
	let content = View()
		.class("gap-2")
		.child(
			View()
				.class("flex-row justify-between")
				.child(
					Heading(2, "Jump to a category")
						.class(DISPLAY)
						.class("text-xl"),
				)
				.child(close_button("Close search", move || close.close_sheet())),
		)
		.child(crate::components::sketch::sketch_input(field))
		.child(
			// A phone has no Enter key to press, so the hint is for keyboards.
			Text("Enter opens the first match.")
				.class("text-sm max-[599px]:hidden")
				.class(TEXT_INK_3),
		)
		.children(rows.into_iter().enumerate().map(|(index, (id, label, available, state, group))| {
			// The plan's groups head the list, as they do on the Plan.
			let heading = (previous_group.as_deref() != Some(group.as_str()))
				.then(|| group_name(&group))
				.flatten()
				.map(|name| {
					Text(name)
						.role(leptoskit::native::Role::Heading)
						.class("px-2 pt-4 pb-1.5 text-[0.8125rem] font-bold")
						.class(TEXT_INK_3)
				});
			previous_group = Some(group);
			let go = go.clone();
			let first = index == 0;
			let (badge, words) = hues.get(&label).copied().unwrap_or_else(|| hue_for(&label)).badge();
			let initial = tile_marks.get(label.as_str()).cloned().unwrap_or_default();
			let row = Pressable(label.clone())
				.class("relative min-h-11 flex-row items-center gap-3 rounded-lg px-2 py-1")
				.class(HOVER_BG_MIST_2)
				// The match Enter opens wears the hover wash, so the hint
				// above points at something.
				.class(if first { tone_class("min-[600px]:bg", MIST_2) } else { String::new() })
				.child(
					View()
						.aria_hidden(true)
						.class("size-7 shrink-0 items-center justify-center rounded-md")
						.class(tone_class("bg", badge))
						.child(
							Text(initial)
								.class("text-[0.8125rem] font-bold")
								.class(tone_class("text", words)),
						),
				)
				.child(Text(label).class("min-w-0 flex-1 text-base"))
				.child(
					Text(budget_amount(available, &currency))
						.class(FIGURES)
						.class("text-sm")
						.class(match state {
							MoneyState::Overspent => TEXT_OVERSPENT_PEN,
							MoneyState::NeedsMoney => TEXT_NEEDS_MONEY_PEN,
							_ => TEXT_INK_2,
						}),
				)
				.on_press(move || go(&id));
			View().class("w-full gap-0").children(heading).child(row)
		}));
	let close = selection.clone();
	tall_sheet(
		"Jump to a category",
		ledger_layout::Parts::titled(content),
		move || close.close_sheet(),
	)
	.initial_focus("plan-jump-query")
}
