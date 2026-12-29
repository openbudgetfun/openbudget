//! Previewing cover sources and moves between Plan categories.

use std::collections::BTreeMap;

use leptoskit::native::EventOutcome;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::Sign;
use openbudget_api::BudgetMonth;
use openbudget_api::EnvelopeMonth;

use crate::components::balances::budget_amount;
use crate::components::calm::Rule;
use crate::components::calm::{self};
use crate::components::calm_forms::submits;
use crate::components::ledger_layout;
use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use crate::components::number_field::Pad;
use crate::components::plan_inspector;
use crate::components::plan_money::Change;
use crate::components::plan_money::Money;
use crate::components::plan_money::Transfer;
use crate::components::plan_money::find_row;
use crate::components::plan_table::Selection;
use crate::components::plan_table::{self};
use crate::components::sketch;
use crate::components::sketch::NumberLook;
use crate::navigation;
use crate::theme::*;

#[derive(Clone, Default)]
pub(crate) struct MoveDraft {
	amount: String,
	search: String,
	destination: Option<String>,
	/// Whether the phone keypad is open. It stays closed until the figure is
	/// tapped or a destination is chosen with no amount yet, so the list of
	/// destinations has the screen.
	typing: bool,
}

pub(crate) type MoveDrafts = RwSignal<BTreeMap<String, MoveDraft>>;

pub(crate) fn cover_sources(month: &BudgetMonth, destination: &str) -> Vec<(Option<String>, i64)> {
	let mut sources: Vec<_> = plan_table::rows(month)
		.filter_map(|row| {
			let id = row.envelope.id.as_ref()?;
			(id != destination && row.available_minor > 0)
				.then(|| (Some(id.clone()), row.available_minor))
		})
		.collect();
	sources.sort_by_key(|(_, available)| std::cmp::Reverse(*available));
	if month.summary.ready_to_assign_minor > 0 {
		sources.insert(0, (None, month.summary.ready_to_assign_minor));
	}
	sources
}

fn amounts(currency: &str, before: i64, after: i64) -> String {
	format!(
		"{} → {}",
		budget_amount(before, currency),
		budget_amount(after, currency)
	)
}

fn header(title: &str, selection: &Selection) -> Element {
	let close = selection.clone();
	View()
		.class("flex-row items-center justify-between gap-3")
		.child(
			Heading(2, title.to_owned())
				.class(DISPLAY)
				.class("min-w-0 flex-1").class(crate::theme::SHEET_TITLE),
		)
		.child(
			plan_inspector::close_button("Close", move || close.close_sheet())
				.id("plan-money-close"),
		)
}

pub(crate) fn cover(
	month: &BudgetMonth,
	row: &EnvelopeMonth,
	money: &Money,
	selection: &Selection,
) -> Element {
	let Some(id) = row.envelope.id.as_ref() else {
		return View();
	};
	let need = row.available_minor.saturating_neg();
	let currency = &month.currency_code;
	let title = format!(
		"Cover {}’s {}",
		row.envelope.name,
		budget_amount(need.max(0), currency)
	);
	let suggestions = cover_sources(month, id);
	let initial_focus = if need > 0 && !suggestions.is_empty() {
		"plan-cover-source-0"
	} else {
		"plan-money-close"
	};
	let mut content = View().class("gap-3");
	if need <= 0 {
		content = content.child(Text("This category is already covered."));
	} else if suggestions.is_empty() {
		content = content.child(Text("There’s no money available to cover this category."));
	} else {
		let roving = remember(|| 0_usize);
		let index = roving.get().min(suggestions.len() - 1);
		let focus = FocusRequest::new();
		let max = suggestions.len() - 1;
		let list = View()
			.role(Role::List)
			.aria_label("Sources for covering")
			.on_key(move |key| {
				let next = match key.key.as_str() {
					"ArrowDown" => (index + 1).min(max),
					"ArrowUp" => index.saturating_sub(1),
					"Home" => 0,
					"End" => max,
					_ => return EventOutcome::Unhandled,
				};
				roving.set(next);
				focus.request();
				EventOutcome::Handled
			})
			.children(
				suggestions
					.into_iter()
					.enumerate()
					.map(|(rank, (from, available))| {
						let source = from.as_deref().and_then(|id| find_row(month, id));
						let source_name =
							source.map_or("Ready to assign", |row| row.envelope.name.as_str());
						let minor = available.min(need);
						let transfer = Transfer {
							from,
							to: Some(id.clone()),
							minor,
						};
						let amount = budget_amount(minor, currency);
						let label = format!(
							"Covered {amount} on {} from {source_name}",
							row.envelope.name
						);
						let select = selection.clone();
						let money = money.clone();
						let source_id = format!("plan-cover-source-{rank}");
						let action = Pressable(format!("Cover {amount} from {source_name}"))
							.id(source_id)
							.class("min-h-11 gap-1 py-2 px-2")
							.class(tone_class("bg", if rank == 0 { SELECT } else { PAPER }))
							.tab_index(if rank == index { 0 } else { -1 })
							.child(Text(source_name.to_owned()).class("font-bold"))
							.child(calm::data_row(
								source_name,
								None,
								&amounts(currency, available, available - minor),
							))
							.child(calm::data_row(
								&row.envelope.name,
								None,
								&amounts(
									currency,
									row.available_minor,
									row.available_minor.saturating_add(minor),
								),
							))
							.children(
								source
									.is_none()
									.then(|| Text("Money without a job yet.").class("text-sm")),
							)
							.children(source.is_some_and(|row| row.goal.is_some()).then(|| {
								Text("Taking from a target can slow it down.").class("text-sm")
							}))
							.on_press(move || {
								select.close_sheet();
								money.apply(Change {
									label: label.clone(),
									moves: vec![transfer.clone()],
								});
							});
						View()
							.role(Role::ListItem)
							.child(if rank == index {
								action.focus_on(focus)
							} else {
								action
							})
							.child(calm::rule(Rule::Light))
					}),
			);
		content = content.child(list);
	}
	let close = selection.clone();
	plan_inspector::sheet(
		&title,
		ledger_layout::Parts::new(plan_inspector::pane(content)).header(header(&title, selection)),
		move || close.close_sheet(),
	)
	.initial_focus(initial_focus)
}

/// The label over each of the sheet's fields, as `sketch::labeled_editor`
/// writes it.
const LABEL: &str = "text-base font-semibold";

/// The phone's amount while the keypad is closed: the figure alone, which
/// opens the keypad when tapped.
fn closed_figure(code: &str, text: &str, open: impl Fn() + Send + Sync + 'static) -> Element {
	let symbol = openbudget_money::currency_symbol_for_code(code);
	let empty = text.is_empty();
	let shown = if empty { format!("{symbol}0") } else { format!("{symbol}{text}") };
	Pressable(format!("Move amount {shown}"))
		.role(Role::TextBox)
		.id("plan-move-amount")
		.test_id("plan-move-closed")
		.class("relative min-h-12 min-w-0 justify-center px-1")
		.child(
			Text(shown)
				.class(crate::theme::FIGURES)
				.class("text-2xl leading-8")
				.class(tone_class("text", if empty { crate::theme::INK_3 } else { crate::theme::INK })),
		)
		.child(
			View()
				.aria_hidden(true)
				.class("absolute bottom-0 left-0 h-0.5 w-full")
				.class(crate::theme::BG_BALLPOINT),
		)
		.on_press(open)
}

pub(crate) fn move_sheet(
	month: &BudgetMonth,
	from: &EnvelopeMonth,
	money: &Money,
	selection: &Selection,
	drafts: MoveDrafts,
) -> Element {
	let Some(id) = from.envelope.id.clone() else {
		return View();
	};
	let draft = drafts
		.with(|drafts| drafts.get(&id).cloned())
		.unwrap_or_default();
	let title = format!("Move from {}", from.envelope.name);
	let code = &month.currency_code;
	let field = {
		let (reads, writes) = (id.clone(), id.clone());
		NumberField::new(
			&("move", &id),
			Kind::money(code, Sign::Unsigned),
			move || {
				drafts
					.try_with_untracked(|drafts| drafts.get(&reads).map(|draft| draft.amount.clone()))
					.flatten()
			},
			move |amount| {
				let _ = drafts.try_update(|drafts| {
					drafts.entry(writes.clone()).or_default().amount = amount;
				});
			},
		)
	};
	let minor = field.value(&draft.amount).ok();
	let search = draft.search.trim().to_lowercase();
	let candidates: Vec<_> = plan_table::rows(month)
		.filter(|row| {
			row.envelope
				.id
				.as_ref()
				.is_some_and(|candidate| *candidate != id)
		})
		.collect();
	let destination = candidates
		.iter()
		.copied()
		.find(|row| draft.destination.is_some() && row.envelope.id == draft.destination);
	let destination_focus = FocusRequest::new();
	let commit_focus = FocusRequest::new();
	let choose = {
		let id = id.clone();
		let field = field.clone();
		move |destination: String| {
			// Choosing puts the keypad away, which finishes its sum.
			field.settle();
			drafts.update(|drafts| {
				let draft = drafts.entry(id.clone()).or_default();
				draft.destination = Some(destination.clone());
				// With somewhere chosen and nothing typed, the amount is next.
				draft.typing = draft.amount.is_empty();
			});
			commit_focus.request();
		}
	};
	let reason = match (minor, destination) {
		(..) if money.blocked() => Some("Finish the change already on your plan first.".into()),
		(None | Some(0), _) => Some(
			field
				.sum_problem(&draft.amount)
				.unwrap_or_else(|| "Type an amount first.".into()),
		),
		(Some(minor), _) if minor > from.available_minor => {
			Some(format!(
				"{} has {} available.",
				from.envelope.name,
				budget_amount(from.available_minor, code)
			))
		}
		(_, None) => Some("Choose where the money goes.".into()),
		_ => None,
	};
	let amount = if navigation::table_width() {
		field.editor(
			"Move amount",
			NumberLook {
				symbol: "",
				hero: false,
				seed: 53,
			},
			&draft.amount,
			None,
			|input| {
				submits(
					input
						.id("plan-move-amount")
						.placeholder(format!(
							"{}0.00",
							openbudget_money::currency_symbol_for_code(code)
						)),
					move || destination_focus.request(),
				)
			},
		)
	} else {
		let figure = if draft.typing {
			let done = id.clone();
			field.pad(
				Pad {
					label: "Move amount",
					id: Some("plan-move-amount"),
					..Pad::default()
				},
				&draft.amount,
				move || {
					drafts.update(|drafts| drafts.entry(done.clone()).or_default().typing = false);
					destination_focus.request();
				},
				None,
			)
		} else {
			let id = id.clone();
			View()
				.class("gap-1")
				.child(closed_figure(code, &draft.amount, move || {
					drafts.update(|drafts| drafts.entry(id.clone()).or_default().typing = true)
				}))
				.children(field.problem(&draft.amount))
		};
		View()
			.class("gap-1")
			.child(Text("Move amount").aria_hidden(true).class(LABEL))
			.child(figure)
	};
	let changing_search = {
		let id = id.clone();
		move |search: &str| {
			drafts.update(|drafts| {
				let draft = drafts.entry(id.clone()).or_default();
				draft.search = search.to_owned();
				draft.destination = None;
			})
		}
	};
	let first = candidates
		.iter()
		.find(|row| row.envelope.name.to_lowercase().contains(&search))
		.and_then(|row| row.envelope.id.clone());
	let search_input = submits(
		TextInput()
			.aria_label("Find a destination")
			.placeholder("Find a category")
			.value(draft.search)
			.class("min-h-11")
			.focus_on(destination_focus)
			.on_change(changing_search),
		{
			let choose = choose.clone();
			move || {
				if let Some(id) = &first {
					choose(id.clone());
				}
			}
		},
	);
	let preview = destination
		.zip(minor)
		.filter(|(_, amount)| *amount > 0 && *amount <= from.available_minor)
		.map(|(destination, minor)| {
			View()
				.class("gap-2")
				.child(calm::data_row(
					&from.envelope.name,
					None,
					&amounts(code, from.available_minor, from.available_minor - minor),
				))
				.child(calm::data_row(
					&destination.envelope.name,
					None,
					&amounts(
						code,
						destination.available_minor,
						destination.available_minor.saturating_add(minor),
					),
				))
		});
	let move_label = minor.filter(|amount| *amount > 0).map_or_else(
		|| "Move money".into(),
		|minor| format!("Move {}", budget_amount(minor, code)),
	);
	let action = {
		let select = selection.clone();
		let money = money.clone();
		let id = id.clone();
		let from_name = from.envelope.name.clone();
		let destination =
			destination.map(|row| (row.envelope.name.clone(), row.envelope.id.clone()));
		let amount = minor.map(|minor| budget_amount(minor, code));
		move || {
			let (Some(minor), Some((name, Some(to))), Some(amount)) =
				(minor, &destination, &amount)
			else {
				return;
			};
			select.close_sheet();
			money.apply(Change {
				label: format!("Moved {amount} from {from_name} to {name}"),
				moves: vec![Transfer {
					from: Some(id.clone()),
					to: Some(to.clone()),
					minor,
				}],
			});
			drafts.update(|drafts| {
				drafts.remove(&id);
			});
		}
	};
	let enabled = reason.is_none();
	let close = selection.clone();
	let cancel = selection.clone();
	let clear = id.clone();
	let mut options = View()
		.role(Role::List)
		.aria_label("Move destinations")
		.class("gap-1");
	// Destinations sit under their plan group's name, as on the Plan.
	let group_name = |id: &str| {
		month
			.categories
			.iter()
			.find(|group| group.id.as_deref() == Some(id))
			.map(|group| group.name.clone())
	};
	let mut previous_group: Option<String> = None;
	for row in candidates
		.into_iter()
		.filter(|row| row.envelope.name.to_lowercase().contains(&search))
	{
		let Some(to) = row.envelope.id.clone() else {
			continue;
		};
		let choose = choose.clone();
		let selected = draft.destination.as_ref() == Some(&to);
		let name = &row.envelope.name;
		let group = row.envelope.category_id.clone();
		let heading = (previous_group.as_deref() != Some(group.as_str()))
			.then(|| group_name(&group))
			.flatten()
			.map(|group| {
				Text(group)
					.role(Role::Heading)
					.class("px-2 pt-3 pb-1 text-[0.8125rem] font-bold")
					.class(crate::theme::TEXT_INK_3)
			});
		previous_group = Some(group);
		options = options.child(
			View()
				.role(Role::ListItem)
				.children(heading)
				.child(
					Pressable(name.clone())
						.test_id(format!("destination-{to}"))
						.class("min-h-11 flex-row items-center justify-between gap-2 px-2")
						.class(tone_class("bg", if selected { SELECT } else { PAPER }))
						.aria_pressed(selected)
						.child(
							Text(name.clone())
								.class("min-w-0 shrink text-base font-semibold")
								.class(crate::theme::LEADING),
						)
						.child(
							// The highlight sits at the top of its box; centre it
							// on the name.
							View().class("shrink-0 self-center").child(calm::money_marker(
								plan_table::state(row),
								&budget_amount(row.available_minor, code),
								"text-sm",
								"size-3.5",
								42,
							)),
						)
						.on_press(move || choose(to.clone())),
				)
				.child(calm::rule(Rule::Light)),
		);
	}
	// Moving all of it is the commonest amount, so it is one tap.
	let everything = (from.available_minor > 0).then(|| {
		let id = id.clone();
		let decimals = u32::from(currency_decimals_for_code(code));
		let whole = from.available_minor;
		let text = if decimals == 0 {
			whole.to_string()
		} else {
			let unit = 10_i64.pow(decimals);
			format!("{}.{:0width$}", whole / unit, whole % unit, width = decimals as usize)
		};
		calm::action(format!("Move all {}", budget_amount(whole, code)))
			.test_id("plan-move-all")
			.class("self-start")
			.on_press(move || {
				drafts.update(|drafts| {
					let draft = drafts.entry(id.clone()).or_default();
					draft.amount = text.clone();
					draft.typing = false;
				})
			})
	});
	let content = View()
		.class("gap-3")
		.child(calm::data_row(
			"Available",
			None,
			&budget_amount(from.available_minor, code),
		))
		.children(everything)
		.child(amount)
		.child(
			View()
				.class("gap-2 pt-2")
				// The same label as the amount's, so the two read as one form.
				.child(Text("Move to").class(LABEL))
				.child(sketch::sketch_input(search_input)),
		)
		.child(options);
	// The preview and the action stay pinned below the list of destinations.
	let footer = View()
		.class("gap-2")
		.children(preview)
		.child(calm::primary_with_reason(
			sketch::SketchPrimary(move_label)
				.focus_on(commit_focus)
				.on_press(action.clone()),
			reason,
		))
		.child(
			calm::action("Cancel")
				.class("self-start")
				.on_press(move || {
					drafts.update(|drafts| {
						drafts.remove(&clear);
					});
					cancel.close_sheet();
				}),
		);
	plan_inspector::tall_sheet(
		&title,
		ledger_layout::Parts::new(plan_inspector::pane(content))
			.header(header(&title, selection))
			.footer(footer),
		move || close.close_sheet(),
	)
	.initial_focus("plan-move-amount")
	.on_key(move |key| {
		if enabled && key.key == "Enter" && (key.meta || key.ctrl) {
			action();
			EventOutcome::Handled
		} else {
			EventOutcome::Unhandled
		}
	})
}
